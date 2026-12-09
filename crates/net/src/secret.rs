use std::fmt;

/// A map's secret: 32 random bytes that make someone a member (ADR 0006).
///
/// It never goes over the wire; only HMAC proofs derived from it do
/// (security invariant 2). `Debug` doesn't show it.
#[derive(Clone, PartialEq, Eq)]
pub struct MapSecret(pub [u8; 32]);

impl fmt::Debug for MapSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MapSecret(..)")
    }
}
