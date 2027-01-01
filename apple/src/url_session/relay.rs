//! Only one of the checked connections carries the request.
use socket2::{Domain, Socket, Type};
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::{fd::AsRawFd, unix::net::UnixStream};
use std::time::{Duration, Instant};

pub(super) fn listen(scheme: &str, host: &str, ip: IpAddr) -> io::Result<(TcpListener, bool)> {
    let host = host.trim_end_matches('.');
    let plain = scheme == "http";
    if !plain && cfg!(target_os = "macos") && host == "localhost" {
        return Err(io::Error::other(
            "For HTTPS to localhost on macOS, grant and use a loopback IP",
        ));
    }
    // URLSession bypasses proxies on loopback. For an HTTPS literal only the port
    // changes, preserving the certificate identity. Names use SOCKS to preserve SNI.
    let direct =
        plain || (ip.is_loopback() && host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok());
    let bind = if direct && ip.is_loopback() {
        ip
    } else {
        Ipv4Addr::LOCALHOST.into()
    };
    Ok((TcpListener::bind((bind, 0))?, direct))
}

fn descriptor(socket: &impl AsRawFd, events: i16) -> libc::pollfd {
    libc::pollfd {
        fd: socket.as_raw_fd(),
        events,
        revents: 0,
    }
}

// The first descriptor is always cancellation. It wins a tie.
fn poll(fds: &mut [libc::pollfd], timeout: Duration) -> io::Result<bool> {
    let millis = timeout.as_millis().max(1) as i32;
    // All descriptors stay borrowed until poll returns.
    let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, millis) };
    if ready < 0 {
        return Err(io::Error::last_os_error());
    }
    if fds[0].revents != 0 {
        return Err(io::Error::other("HTTP relay interrupted"));
    }
    Ok(ready > 0)
}

const LIMIT: Duration = Duration::from_secs(30);

pub(super) fn wait(socket: &impl AsRawFd, events: i16, stop: &UnixStream) -> io::Result<()> {
    let mut fds = [descriptor(stop, libc::POLLIN), descriptor(socket, events)];
    if poll(&mut fds, LIMIT)? {
        Ok(())
    } else {
        Err(io::ErrorKind::TimedOut.into())
    }
}

fn start(target: SocketAddr) -> io::Result<Socket> {
    let socket = Socket::new(Domain::for_address(target), Type::STREAM, None)?;
    socket.set_nonblocking(true)?;
    match socket.connect(&target.into()) {
        Ok(()) => Ok(socket),
        Err(e) if e.raw_os_error() == Some(libc::EINPROGRESS) => Ok(socket),
        Err(e) => Err(e),
    }
}

// Stagger TCP attempts under one deadline (RFC 8305 §5). Dropping the rest
// before returning the winner keeps even a POST out of every other socket.
fn connect(targets: &[SocketAddr], stop: &UnixStream) -> io::Result<TcpStream> {
    let mut next = targets.iter();
    let mut pending = Vec::new();
    let mut fds = vec![descriptor(stop, libc::POLLIN)];
    let mut due = Instant::now();
    let deadline = due + LIMIT;
    let mut last = io::ErrorKind::InvalidInput.into();
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if now >= due {
            if let Some(&target) = next.next() {
                match start(target) {
                    Ok(socket) => {
                        pending.push(socket);
                        due = now + Duration::from_millis(250);
                    }
                    Err(e) => {
                        last = e;
                        due = now + Duration::from_millis(10);
                    }
                }
            }
        }
        if next.len() == 0 {
            if pending.is_empty() {
                return Err(last);
            }
            due = deadline;
        }
        fds.truncate(1);
        fds.extend(pending.iter().map(|s| descriptor(s, libc::POLLOUT)));
        if !poll(&mut fds, due.min(deadline).saturating_duration_since(now))? {
            continue;
        }
        for i in (0..pending.len()).rev() {
            if fds[i + 1].revents == 0 {
                continue;
            }
            let socket = pending.remove(i);
            if let Some(e) = socket.take_error()? {
                last = e;
                due = due.min(Instant::now() + Duration::from_millis(10));
            } else {
                socket.set_nonblocking(false)?;
                return Ok(socket.into());
            }
        }
    }
}

pub(super) fn forward(
    listener: TcpListener,
    targets: &[SocketAddr],
    direct: bool,
    stop: UnixStream,
) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    wait(&listener, libc::POLLIN, &stop)?;
    let (mut client, _) = listener.accept()?;
    drop(listener);
    client.set_nonblocking(false)?;
    if !direct {
        handshake(&mut client, &stop)?;
    }
    let upstream = connect(targets, &stop)?;
    if !direct {
        client.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])?;
    }
    let (from, to) = (client.try_clone()?, upstream.try_clone()?);
    std::thread::Builder::new().spawn(move || copy_then_close(from, to))?;
    copy_then_close(upstream, client);
    Ok(())
}

// Consume the SOCKS5 destination (RFC 1928). Only the carrier chooses the peer.
fn handshake(client: &mut TcpStream, stop: &UnixStream) -> io::Result<()> {
    let byte = || {
        wait(client, libc::POLLIN, stop)?;
        let mut b = [0];
        (&*client).read_exact(&mut b)?;
        Ok::<_, io::Error>(b[0])
    };
    if byte()? != 5 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut anonymous = false;
    for _ in 0..byte()? {
        anonymous |= byte()? == 0;
    }
    if !anonymous {
        return Err(io::ErrorKind::InvalidData.into());
    }
    (&*client).write_all(&[5, 0])?;
    if [byte()?, byte()?, byte()?] != [5, 1, 0] {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let address: usize = match byte()? {
        1 => 4,
        4 => 16,
        3 => byte()?.into(),
        _ => return Err(io::ErrorKind::InvalidData.into()),
    };
    for _ in 0..address + 2 {
        byte()?;
    }
    Ok(())
}

/// Either direction ending ends the hop: URLSession closes its side when the task ends.
fn copy_then_close(mut from: TcpStream, mut to: TcpStream) {
    let _ = io::copy(&mut from, &mut to);
    let _ = from.shutdown(Shutdown::Both);
    let _ = to.shutdown(Shutdown::Both);
}
