//! One connection to the address admitted by the HTTP carrier.
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::{fd::AsRawFd, unix::net::UnixStream};

pub(super) fn listen(scheme: &str, host: &str, ip: IpAddr) -> std::io::Result<(TcpListener, bool)> {
    let host = host.trim_end_matches('.');
    let plain = scheme == "http";
    if !plain && cfg!(target_os = "macos") && host == "localhost" {
        return Err(std::io::Error::other(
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

pub(super) fn wait(socket: &impl AsRawFd, events: i16, stop: &UnixStream) -> std::io::Result<()> {
    let poll = |fd, events| libc::pollfd {
        fd,
        events,
        revents: 0,
    };
    let mut fds = [
        poll(socket.as_raw_fd(), events),
        poll(stop.as_raw_fd(), libc::POLLIN),
    ];
    // Both descriptors stay borrowed until poll returns. Cancellation wins a tie.
    let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, 30_000) };
    if ready > 0 && fds[1].revents == 0 {
        Ok(())
    } else {
        Err(std::io::Error::other("HTTP relay interrupted"))
    }
}

pub(super) fn forward(
    listener: TcpListener,
    target: SocketAddr,
    direct: bool,
    stop: UnixStream,
) -> std::io::Result<()> {
    use socket2::{Domain, Socket, Type};
    listener.set_nonblocking(true)?;
    wait(&listener, libc::POLLIN, &stop)?;
    let (mut client, _) = listener.accept()?;
    drop(listener);
    client.set_nonblocking(false)?;
    if !direct {
        handshake(&mut client, &stop)?;
    }
    let socket = Socket::new(Domain::for_address(target), Type::STREAM, None)?;
    socket.set_nonblocking(true)?;
    if let Err(error) = socket.connect(&target.into()) {
        if error.raw_os_error() != Some(libc::EINPROGRESS) {
            return Err(error);
        }
        wait(&socket, libc::POLLOUT, &stop)?;
        if let Some(error) = socket.take_error()? {
            return Err(error);
        }
    }
    socket.set_nonblocking(false)?;
    let upstream: TcpStream = socket.into();
    if !direct {
        client.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])?;
    }
    let (from, to) = (client.try_clone()?, upstream.try_clone()?);
    std::thread::Builder::new().spawn(move || copy_then_close(from, to))?;
    copy_then_close(upstream, client);
    Ok(())
}

// Consume the SOCKS5 destination (RFC 1928). Only the carrier chooses the peer.
fn handshake(client: &mut TcpStream, stop: &UnixStream) -> std::io::Result<()> {
    let byte = || {
        wait(client, libc::POLLIN, stop)?;
        let mut b = [0];
        (&*client).read_exact(&mut b)?;
        Ok::<_, std::io::Error>(b[0])
    };
    if byte()? != 5 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut anonymous = false;
    for _ in 0..byte()? {
        anonymous |= byte()? == 0;
    }
    if !anonymous {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    (&*client).write_all(&[5, 0])?;
    if [byte()?, byte()?, byte()?] != [5, 1, 0] {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let address: usize = match byte()? {
        1 => 4,
        4 => 16,
        3 => byte()?.into(),
        _ => return Err(std::io::ErrorKind::InvalidData.into()),
    };
    for _ in 0..address + 2 {
        byte()?;
    }
    Ok(())
}

/// Either direction ending ends the hop: URLSession closes its side when the task ends.
fn copy_then_close(mut from: TcpStream, mut to: TcpStream) {
    let _ = std::io::copy(&mut from, &mut to);
    let _ = from.shutdown(Shutdown::Both);
    let _ = to.shutdown(Shutdown::Both);
}
