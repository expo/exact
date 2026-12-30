//! One authenticated connection per save (LLP 1199 D3).
use super::*;
use ring::{aead, hmac};
use std::net::{TcpListener, TcpStream};

pub(super) struct Pair {
    listener: TcpListener,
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

    pub(super) fn accept(&self, until: Instant) -> Result<Connection> {
        let mut stream = loop {
            match self.listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < until => {
                    thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(e.into()),
            }
        };
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;
        let mut hello = [0; 48];
        stream.read_exact(&mut hello)?;
        if hello[..16] != self.identity {
            return Err("The phone belongs to another launch.".into());
        }
        let challenge = random::<32>()?;
        let key = hmac::Key::new(hmac::HMAC_SHA256, &self.key);
        let message = |role: &[u8]| [role, &hello, &challenge].concat();
        let derive = |role| hmac::sign(&key, &message(role));
        stream.write_all(&challenge)?;
        stream.write_all(derive(b"mac").as_ref())?;
        let mut proof = [0; 32];
        stream
            .read_exact(&mut proof)
            .map_err(|_| "The phone closed the connection before proving its key.")?;
        hmac::verify(&key, &message(b"phone"), &proof)
            .map_err(|_| "The phone did not prove the pairing key.")?;
        let cipher = |role| {
            aead::UnboundKey::new(&aead::AES_256_GCM, derive(role).as_ref())
                .map(aead::LessSafeKey::new)
                .map_err(|_| "Cannot initialize phone encryption.")
        };
        Ok(Connection {
            stream,
            save: cipher(b"save")?,
            reply: cipher(b"reply")?,
        })
    }

    pub(super) fn connect(&self, seconds: u64) -> Result<Connection> {
        let until = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < until {
            if let Ok(connection) = self.accept(until) {
                return Ok(connection);
            }
        }
        Err("No paired iPhone replied. Allow Local Network access, check that the app is open on the same network and save again.".into())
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
    assert_ne!(pair.key, other.key);
    assert_ne!(pair.identity, other.identity);
    for identity in [other.identity, pair.identity] {
        let mut client = TcpStream::connect(pair.listener.local_addr().unwrap()).unwrap();
        let timeout = Duration::from_secs(5);
        client.set_read_timeout(Some(timeout)).unwrap();
        client.write_all(&identity).unwrap();
        client.write_all(&[0; 32]).unwrap();
        thread::scope(|scope| {
            let server = scope.spawn(|| pair.accept(Instant::now() + timeout).is_err());
            if identity == pair.identity {
                client.read_exact(&mut [0; 64]).unwrap();
                client.write_all(&[0; 32]).unwrap();
            }
            assert!(server.join().unwrap());
            assert_eq!(client.read(&mut [0; 1]).unwrap(), 0);
        });
    }
}
