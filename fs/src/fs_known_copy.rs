use std::io::{self, Read, Write};

pub(super) fn copy(
    mut source: impl Read,
    mut destination: impl Write,
    cleanup: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    if let Err(error) = io::copy(&mut source, &mut destination) {
        let _ = cleanup();
        return Err(error);
    }
    Ok(())
}

#[test]
fn failed_copy_keeps_the_read_error_even_when_cleanup_fails() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::UnexpectedEof.into())
        }
    }

    let mut partial = Vec::new();
    let mut cleaned = false;
    let error = copy(b"start".chain(Broken), &mut partial, || {
        cleaned = true;
        Err(io::ErrorKind::PermissionDenied.into())
    })
    .unwrap_err();
    assert!(cleaned);
    assert_eq!(partial, b"start");
    assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
}
