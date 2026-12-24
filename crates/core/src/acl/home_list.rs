//! A map's homes as signed snapshots: the [`HomeList`] the owner or a
//! manager signs, and the [`CarriedHomes`] that take the homes in force
//! past a handover.

use sha2::{Digest, Sha256};

use super::{
    Handover, InvalidSnapshot, MapRoles, Reader, SigningKey, SigningPublicKey, read_signature,
};
use crate::system::SystemId;

/// The home systems of a gated map, signed by the owner or a manager. It
/// may be empty: the map has no homes yet.
///
/// Its canonical byte form ([`to_bytes`](Self::to_bytes)) is the signer's
/// public key, `version: u64` BE, `handovers: u8`, `count: u8`, each home's
/// system ID as `u32` BE in the list's order, then the 64-byte signature.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HomeList {
    signer: SigningPublicKey,
    version: u64,
    handovers: u8,
    homes: Vec<SystemId>,
    signature: [u8; 64],
}

impl HomeList {
    /// The most homes a list holds.
    pub const MAX_HOMES: usize = 100;

    /// The longest canonical byte form.
    pub(super) const MAX_BYTES: usize = 32 + 8 + 1 + 1 + 4 * Self::MAX_HOMES + 64;

    const TAG: &[u8] = b"polarized homes v1\0";

    /// Versions go up by one per edit, so one above this was inflated.
    /// Nobody signs on top of a manager's list at such a version: that
    /// would take the inflated number over into a list that still counts
    /// once the manager is removed.
    const HIGHEST_HONEST_VERSION: u64 = 1 << 62;

    /// Signs a home list with `key`, keeping the order of `homes`. Refuses
    /// duplicates and more than [`MAX_HOMES`](Self::MAX_HOMES).
    ///
    /// `handovers` is how many times ownership had been handed over when it
    /// was signed. That tells a list a key signed as the owner from one it
    /// signed before it became the owner, as a manager or an earlier owner:
    /// only the first supersedes the homes the handover carried
    /// ([`CarriedHomes`]). [`MapRoles::sign_homes`] fills it in.
    pub fn sign(
        key: &SigningKey,
        version: u64,
        handovers: u8,
        homes: Vec<SystemId>,
    ) -> Result<Self, InvalidSnapshot> {
        check(&homes)?;
        let mut list = Self {
            signer: key.public(),
            version,
            handovers,
            homes,
            signature: [0; 64],
        };
        list.signature = key.sign(Self::TAG, &list.body());
        Ok(list)
    }

    pub fn signer(&self) -> SigningPublicKey {
        self.signer
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// In the order they were added: chains are stacked in it.
    pub fn homes(&self) -> &[SystemId] {
        &self.homes
    }

    /// How many times ownership had been handed over when it was signed.
    pub(super) fn handovers(&self) -> usize {
        usize::from(self.handovers)
    }

    fn body(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(42 + 4 * self.homes.len());
        out.extend_from_slice(&self.signer.0);
        out.extend_from_slice(&self.version.to_be_bytes());
        out.push(self.handovers);
        out.push(self.homes.len() as u8);
        for home in &self.homes {
            out.extend_from_slice(&home.0.to_be_bytes());
        }
        out
    }

    /// The canonical byte form: the body, then the signature.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.body();
        out.extend_from_slice(&self.signature);
        out
    }

    /// Reads exactly one home list in its canonical byte form and checks
    /// its signature.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InvalidSnapshot> {
        let mut r = Reader(bytes);
        let list = Self::read(&mut r)?;
        if !r.0.is_empty() {
            return Err(InvalidSnapshot::TrailingBytes);
        }
        Ok(list)
    }

    /// Reads one home list from the front of `r`, checking its signature.
    fn read(r: &mut Reader<'_>) -> Result<Self, InvalidSnapshot> {
        let start = r.0;
        let signer = r.key()?;
        let version = r.u64()?;
        let handovers = r.u8()?;
        let count = usize::from(r.u8()?);
        let homes = (0..count)
            .map(|_| Ok(SystemId(u32::from_be_bytes(r.take()?))))
            .collect::<Result<Vec<_>, _>>()?;
        check(&homes)?;
        let body = r.read_since(start);
        let signature = r.take::<64>()?;
        if !signer.verify(Self::TAG, body, &signature) {
            return Err(InvalidSnapshot::BadSignature);
        }
        Ok(Self {
            signer,
            version,
            handovers,
            homes,
            signature,
        })
    }
}

fn check(homes: &[SystemId]) -> Result<(), InvalidSnapshot> {
    if homes.len() > HomeList::MAX_HOMES {
        return Err(InvalidSnapshot::TooMany(homes.len()));
    }
    if (1..homes.len()).any(|i| homes[..i].contains(&homes[i])) {
        return Err(InvalidSnapshot::NotCanonical);
    }
    Ok(())
}

/// Names one link of the ownership chain: the SHA-256 of its canonical
/// byte form.
pub(super) type LinkId = [u8; 32];

pub(super) fn link_id(link: &Handover) -> LinkId {
    Sha256::digest(link.to_bytes()).into()
}

/// The homes in force when ownership was handed over, signed by the owner
/// that handed it over for exactly that link. The old owner's own lists
/// stop counting with the handover; these keep the homes until the new
/// owner has signed a list of its own ([`MapRoles::homes`]).
///
/// They are a snapshot of their own, not a field of [`Handover`], since
/// clients from before signed homes would refuse such a link.
///
/// Its canonical byte form ([`to_bytes`](Self::to_bytes)) is the SHA-256 of
/// the link's canonical byte form, the [`HomeList`] in its canonical byte
/// form, then the 64-byte signature by the list's signer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CarriedHomes {
    link: LinkId,
    list: HomeList,
    signature: [u8; 64],
}

impl CarriedHomes {
    /// The longest canonical byte form.
    pub(super) const MAX_BYTES: usize = 32 + HomeList::MAX_BYTES + 64;

    const TAG: &[u8] = b"polarized carried homes v1\0";

    /// Signs `homes` with `key` as carried by `link`, which `key` signed
    /// too. The rest is as for [`HomeList::sign`].
    pub fn sign(
        key: &SigningKey,
        link: &Handover,
        version: u64,
        handovers: u8,
        homes: Vec<SystemId>,
    ) -> Result<Self, InvalidSnapshot> {
        let mut carried = Self {
            link: link_id(link),
            list: HomeList::sign(key, version, handovers, homes)?,
            signature: [0; 64],
        };
        carried.signature = key.sign(Self::TAG, &carried.body());
        Ok(carried)
    }

    pub fn signer(&self) -> SigningPublicKey {
        self.list.signer
    }

    /// The homes carried.
    pub fn list(&self) -> &HomeList {
        &self.list
    }

    /// The link they were carried by.
    pub(super) fn link(&self) -> LinkId {
        self.link
    }

    fn body(&self) -> Vec<u8> {
        let mut out = self.link.to_vec();
        out.extend_from_slice(&self.list.to_bytes());
        out
    }

    /// The canonical byte form: the body, then the signature.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.body();
        out.extend_from_slice(&self.signature);
        out
    }

    /// Reads exactly one in its canonical byte form and checks its
    /// signature and its list's.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InvalidSnapshot> {
        let mut r = Reader(bytes);
        let link = r.take()?;
        let list = HomeList::read(&mut r)?;
        let body = r.read_since(bytes);
        let signature = read_signature(&mut r, list.signer, Self::TAG, body)?;
        Ok(Self {
            link,
            list,
            signature,
        })
    }
}

impl MapRoles {
    /// Signs `homes` with `key` as the map's next home list: one version
    /// above every one that counts. The caller checks that `key`
    /// [may sign](Self::may_sign_acl) one. Refused with
    /// [`InvalidSnapshot::NoLaterVersion`] on top of a manager's list whose
    /// version was inflated.
    pub fn sign_homes(
        &self,
        key: &SigningKey,
        homes: Vec<SystemId>,
    ) -> Result<HomeList, InvalidSnapshot> {
        let (version, handovers) = self.next_homes(key.public())?;
        HomeList::sign(key, version, handovers, homes)
    }

    /// Signs `homes`, the homes in force, with `key` as carried by `link`,
    /// which hands `key`'s ownership over. The version is chosen, or
    /// refused, as [`sign_homes`](Self::sign_homes) does.
    pub fn sign_carried_homes(
        &self,
        key: &SigningKey,
        link: &Handover,
        homes: Vec<SystemId>,
    ) -> Result<CarriedHomes, InvalidSnapshot> {
        let (version, handovers) = self.next_homes(key.public())?;
        CarriedHomes::sign(key, link, version, handovers, homes)
    }

    /// The version of the next home list, which `key` signs, and the
    /// handovers it has seen.
    fn next_homes(&self, key: SigningPublicKey) -> Result<(u64, u8), InvalidSnapshot> {
        let chain = self.chain();
        let owner = chain.last_owner();
        let inflated = |list: &HomeList| {
            list.version() > HomeList::HIGHEST_HONEST_VERSION
                && list.signer() != key
                && list.signer() != owner
        };
        let mut highest = 0;
        for list in self.signers_homes_in(&chain) {
            if inflated(list) {
                return Err(InvalidSnapshot::NoLaterVersion);
            }
            highest = highest.max(list.version());
        }
        if let Some(carried) = self.carried_homes_in(&chain) {
            let list = carried.list();
            if !inflated(list) {
                highest = highest.max(list.version());
            } else if key != owner {
                return Err(InvalidSnapshot::NoLaterVersion);
            }
            // The new owner's first list ends them, whatever their version.
        }
        let version = (highest.checked_add(1)).ok_or(InvalidSnapshot::NoLaterVersion)?;
        let handovers = u8::try_from(chain.handovers()).expect("at most MAX_HANDOVERS links count");
        Ok((version, handovers))
    }
}
