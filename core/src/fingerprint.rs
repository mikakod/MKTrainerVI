//! Verify known byte ranges without compiling the original instructions into the trainer.
//! A failed read or unavailable hash provider always rejects the range.
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

pub(crate) fn sha256(bytes: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    let len = u32::try_from(bytes.len()).ok()?;
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            bytes.as_ptr(),
            len,
            out.as_mut_ptr(),
            32,
        )
    };
    (status == 0).then_some(out)
}

#[derive(Clone, Copy)]
pub(crate) struct Fingerprint<const N: usize>([u8; 32]);

impl<const N: usize> Fingerprint<N> {
    pub(crate) const fn new(hex: &str) -> Self {
        const fn digit(c: u8) -> u8 {
            match c {
                b'0'..=b'9' => c - b'0',
                b'a'..=b'f' => c - b'a' + 10,
                _ => panic!("invalid SHA-256 digit"),
            }
        }
        let hex = hex.as_bytes();
        assert!(N > 0 && hex.len() == 64);
        let mut bytes = [0; 32];
        let mut i = 0;
        while i < 32 {
            bytes[i] = digit(hex[2 * i]) * 16 + digit(hex[2 * i + 1]);
            i += 1;
        }
        Self(bytes)
    }

    pub(crate) fn matches(&self, bytes: &[u8]) -> bool {
        bytes.len() == N && sha256(bytes) == Some(self.0)
    }

    pub(crate) fn read(&self, at: u64) -> Option<[u8; N]> {
        let bytes = crate::mem::read::<[u8; N]>(at)?;
        self.matches(&bytes).then_some(bytes)
    }

    #[cfg(test)]
    pub(crate) fn fixture(bytes: &[u8; N]) -> Self {
        Self(sha256(bytes).unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_exact_length_and_contents() {
        const TEST: Fingerprint<3> =
            Fingerprint::new("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(TEST.read(b"abc".as_ptr() as u64), Some(*b"abc"));
        assert!(!TEST.matches(b"abd"));
        assert!(!TEST.matches(b"abcd"));
        assert!(!TEST.matches(b"ab"));
        assert!(TEST.read(0).is_none());
    }
}
