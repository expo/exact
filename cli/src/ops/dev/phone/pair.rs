//! One authenticated connection per save (LLP 1199 D3).
use super::*;
use ring::{aead, hmac};
use std::net::{TcpListener, TcpStream};

pub(super) struct Pair {
    pub(super) listener: TcpListener,
    pub(super) identity: [u8; 16],
    pub(super) key: [u8; 32],
}

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| "Cannot generate the phone pairing key.")?;
    Ok(bytes)
}

impl Pair {
    pub(super) fn bind(address: Ipv4Addr) -> Result<Self> {
        let listener = TcpListener::bind((address, 0))?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            identity: random()?,
            key: random()?,
        })
    }

    pub(super) fn configuration(&self) -> Result<Vec<u8>> {
        let addr = self.listener.local_addr()?;
        Ok(serde_json::to_vec(&json!({
            "host": addr.ip(), "port": addr.port(), "identity": self.identity, "key": self.key,
        }))?)
    }

    /// Poll every pending proof, newest first. A silent socket must not spend the time
    /// left for an older phone, or for one that is still reconnecting.
    pub(super) fn connect(&self, seconds: u64) -> Result<Connection> {
        let until = Instant::now() + Duration::from_secs(seconds);
        const MAX_PEERS: usize = 64;
        let mut waiting = Vec::new();
        while Instant::now() < until {
            for _ in 0..MAX_PEERS {
                let Ok((stream, _)) = self.listener.accept() else {
                    break;
                };
                waiting.push(Peer::new(stream)?);
            }
            waiting.drain(..waiting.len().saturating_sub(MAX_PEERS));
            for i in (0..waiting.len()).rev() {
                match waiting[i].poll(self) {
                    Ok(Some(connection)) => return Ok(connection),
                    Ok(None) => {}
                    Err(_) => {
                        waiting.remove(i);
                    }
                }
            }
            thread::sleep(
                until
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(10)),
            );
        }
        Err("No paired iPhone replied. Allow Local Network access, check that the app is open on the same network and save again.".into())
    }

    #[cfg(test)]
    pub(super) fn prove(&self, stream: TcpStream) -> Result<Connection> {
        let mut peer = Peer::new(stream)?;
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if let Some(connection) = peer.poll(self)? {
                return Ok(connection);
            }
            thread::sleep(Duration::from_millis(10));
        }
        Err("The phone did not reply.".into())
    }
}

struct Peer {
    stream: TcpStream,
    hello: [u8; 48],
    challenge: [u8; 32],
    proof: [u8; 32],
    received: usize,
}

impl Peer {
    fn new(stream: TcpStream) -> Result<Self> {
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream,
            hello: [0; 48],
            challenge: [0; 32],
            proof: [0; 32],
            received: 0,
        })
    }

    fn poll(&mut self, pair: &Pair) -> Result<Option<Connection>> {
        let hello = self.received < self.hello.len();
        let remaining = if hello {
            &mut self.hello[self.received..]
        } else {
            &mut self.proof[self.received - self.hello.len()..]
        };
        match self.stream.read(remaining) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            Ok(0) | Err(_) => {
                return Err("The phone closed the connection before proving its key.".into())
            }
            Ok(n) => {
                self.received += n;
                if n < remaining.len() {
                    return Ok(None);
                }
            }
        }
        let key = hmac::Key::new(hmac::HMAC_SHA256, &pair.key);
        if hello {
            if self.hello[..16] != pair.identity {
                return Err("The phone belongs to another launch.".into());
            }
            self.challenge = random()?;
        }
        let message = |role: &[u8]| [role, &self.hello, &self.challenge].concat();
        let derive = |role| hmac::sign(&key, &message(role));
        if hello {
            self.stream.write_all(&self.challenge)?;
            self.stream.write_all(derive(b"mac").as_ref())?;
            return Ok(None);
        }
        hmac::verify(&key, &message(b"phone"), &self.proof)
            .map_err(|_| "The phone did not prove the pairing key.")?;
        let cipher = |role| {
            aead::UnboundKey::new(&aead::AES_256_GCM, derive(role).as_ref())
                .map(aead::LessSafeKey::new)
                .map_err(|_| "Cannot initialize phone encryption.")
        };
        self.stream.set_nonblocking(false)?;
        Ok(Some(Connection {
            stream: self.stream.try_clone()?,
            save: cipher(b"save")?,
            reply: cipher(b"reply")?,
        }))
    }
}

pub(super) struct Connection {
    stream: TcpStream,
    save: aead::LessSafeKey,
    reply: aead::LessSafeKey,
}

impl Connection {
    pub(super) fn publish(mut self, mut bytes: Vec<u8>) -> Result<()> {
        self.stream
            .set_read_timeout(Some(Duration::from_secs(10)))?;
        self.stream
            .set_write_timeout(Some(Duration::from_secs(10)))?;
        let nonce = random::<12>()?;
        self.save
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::empty(),
                &mut bytes,
            )
            .map_err(|_| "Cannot encrypt this save.")?;
        let size = (nonce.len() + bytes.len()) as u32;
        self.stream.write_all(&size.to_be_bytes())?;
        self.stream.write_all(&nonce)?;
        self.stream.write_all(&bytes)?;
        let mut length = [0; 4];
        self.stream.read_exact(&mut length)?;
        let length = u32::from_be_bytes(length) as usize;
        if !(28..=65536).contains(&length) {
            return Err("Invalid phone reply length.".into());
        }
        let mut nonce = [0; 12];
        self.stream.read_exact(&mut nonce)?;
        let mut reply = vec![0; length - nonce.len()];
        self.stream.read_exact(&mut reply)?;
        let plain = self
            .reply
            .open_in_place(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::empty(),
                &mut reply,
            )
            .map_err(|_| "Cannot verify the phone reply.")?;
        ios::applied(plain)
    }
}

#[test]
fn a_new_launch_replaces_both_credentials_and_refuses_an_unpaired_peer() {
    let pair = Pair::bind(Ipv4Addr::LOCALHOST).unwrap();
    let other = Pair::bind(Ipv4Addr::LOCALHOST).unwrap();
    pair.listener.set_nonblocking(false).unwrap();
    assert_ne!(pair.key, other.key);
    assert_ne!(pair.identity, other.identity);
    for identity in [other.identity, pair.identity] {
        let mut client = TcpStream::connect(pair.listener.local_addr().unwrap()).unwrap();
        let timeout = Duration::from_secs(5);
        client.set_read_timeout(Some(timeout)).unwrap();
        client.write_all(&identity).unwrap();
        client.write_all(&[0; 32]).unwrap();
        thread::scope(|scope| {
            let server = scope.spawn(|| {
                let stream = pair.listener.accept().unwrap().0;
                pair.prove(stream).is_err()
            });
            if identity == pair.identity {
                client.read_exact(&mut [0; 64]).unwrap();
                client.write_all(&[0; 32]).unwrap();
            }
            assert!(server.join().unwrap());
            assert_eq!(client.read(&mut [0; 1]).unwrap(), 0);
        });
    }
}

#[test]
fn a_save_skips_connections_that_the_phone_left() {
    let pair = Pair::bind(Ipv4Addr::LOCALHOST).unwrap();
    let address = pair.listener.local_addr().unwrap();
    let hello = [&pair.identity[..], &[7; 32]].concat();
    let dial = || {
        let mut client = TcpStream::connect(address).unwrap();
        let timeout = Some(Duration::from_secs(15));
        client.set_read_timeout(timeout).unwrap();
        client.write_all(&hello).unwrap();
        client
    };
    let _silent = [dial(), dial(), dial(), dial()];
    drop(dial());
    let mut phone = dial();
    let live = phone.local_addr().unwrap();
    let _unfinished_proof = dial();
    let _late = [(); 4].map(|_| TcpStream::connect(address).unwrap());
    thread::scope(|scope| {
        scope.spawn(|| {
            let mut challenge = [0; 64];
            phone.read_exact(&mut challenge).unwrap();
            let message = [b"phone", &hello[..], &challenge[..32]].concat();
            let key = hmac::Key::new(hmac::HMAC_SHA256, &pair.key);
            phone
                .write_all(hmac::sign(&key, &message).as_ref())
                .unwrap();
        });
        let start = Instant::now();
        let connection = pair.connect(10).unwrap();
        assert!(start.elapsed() < Duration::from_secs(10));
        assert_eq!(connection.stream.peer_addr().unwrap(), live);
    });
}
