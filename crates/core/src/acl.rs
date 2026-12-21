//! A gated map's ACL, owner and managers (ADR 0018), as signed snapshots.
//!
//! Each member has a [`MemberKey`] for each gated map. Three kinds of signed
//! snapshot carry the roles and the ACL, each with its whole list and a
//! version number:
//!
//! - a [`Handover`] is one link of the ownership chain, which starts at the
//!   founding owner's public key;
//! - a [`ManagersList`] is the managers, signed by the owner;
//! - an [`Acl`] is the characters the map admits, signed by the owner or a
//!   manager.
//!
//! Each has one canonical byte form ([`Acl::to_bytes`] and the like): its
//! body, then the signature over a tag for its kind and that body. Reading
//! one back checks the signature, so a snapshot in hand is always signed by
//! its [`signer`](Acl::signer). [`MapRoles`] keeps the snapshots a member
//! knows, merges a peer's into them, and resolves the current owner, the
//! managers and the ACL in force. None of this is in the shared document.

use std::collections::BTreeMap;
use std::fmt;

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

/// A member's signing key for one gated map: a new keypair, made once per
/// member per map and never used for another map (ADR 0003).
///
/// It is secret. Its [`public`](Self::public) half is what the owner, the
/// managers and the ACL's signers are known by.
#[derive(Clone)]
pub struct MemberKey(SigningKey);

impl MemberKey {
    /// A new key from the OS random number source.
    pub fn generate() -> Self {
        let mut secret = [0u8; 32];
        getrandom::fill(&mut secret).expect("the OS random number source failed");
        Self::from_bytes(secret)
    }

    /// The key from its 32 secret bytes, as [`to_bytes`](Self::to_bytes)
    /// gave them.
    pub fn from_bytes(secret: [u8; 32]) -> Self {
        Self(SigningKey::from_bytes(&secret))
    }

    /// The 32 secret bytes, for the member's local map record.
    pub fn to_bytes(&self) -> [u8; 32] {
        self.0.to_bytes()
    }

    pub fn public(&self) -> MemberPublicKey {
        MemberPublicKey(self.0.verifying_key().to_bytes())
    }

    fn sign(&self, tag: &[u8], body: &[u8]) -> [u8; 64] {
        self.0.sign(&message(tag, body)).to_bytes()
    }
}

impl fmt::Debug for MemberKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("MemberKey").field(&self.public()).finish()
    }
}

/// The public half of a [`MemberKey`]: 32 bytes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemberPublicKey([u8; 32]);

impl MemberPublicKey {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn to_bytes(self) -> [u8; 32] {
        self.0
    }

    /// Whether `signature` is this key's, over `tag` and `body`.
    fn verify(self, tag: &[u8], body: &[u8], signature: &[u8; 64]) -> bool {
        VerifyingKey::from_bytes(&self.0).is_ok_and(|key| {
            key.verify_strict(&message(tag, body), &Signature::from_bytes(signature))
                .is_ok()
        })
    }
}

impl fmt::Debug for MemberPublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MemberPublicKey(")?;
        for b in &self.0[..4] {
            write!(f, "{b:02x}")?;
        }
        write!(f, "…)")
    }
}

/// What is signed: the snapshot kind's tag, then its body. The tag keeps a
/// signature over one kind from passing as another.
fn message(tag: &[u8], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(tag.len() + body.len());
    out.extend_from_slice(tag);
    out.extend_from_slice(body);
    out
}

/// Why a snapshot couldn't be signed or read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidSnapshot {
    /// A list longer than its kind allows (this many).
    TooMany(usize),
    /// Read bytes with a list unsorted or holding a duplicate, or a flag
    /// that is neither 0 nor 1.
    NotCanonical,
    /// Read bytes that end too early.
    Truncated,
    /// Read bytes with more after the snapshot.
    TrailingBytes,
    /// Read bytes whose signature isn't its signer's.
    BadSignature,
    /// A handover to a key that isn't on the managers list it carries, or
    /// carrying a list someone other than its signer signed.
    NotAManager,
}

impl fmt::Display for InvalidSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooMany(n) => write!(f, "the list is too long ({n} entries)"),
            Self::NotCanonical => f.write_str("the snapshot isn't in its canonical form"),
            Self::Truncated => f.write_str("the snapshot is cut off"),
            Self::TrailingBytes => f.write_str("unexpected data after the snapshot"),
            Self::BadSignature => f.write_str("the snapshot's signature doesn't match its signer"),
            Self::NotAManager => f.write_str("ownership can only be handed to a manager"),
        }
    }
}

impl std::error::Error for InvalidSnapshot {}

/// Reads fixed-width fields from the front of a byte slice.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], InvalidSnapshot> {
        let (head, rest) = self
            .0
            .split_first_chunk::<N>()
            .ok_or(InvalidSnapshot::Truncated)?;
        self.0 = rest;
        Ok(*head)
    }

    fn u8(&mut self) -> Result<u8, InvalidSnapshot> {
        Ok(self.take::<1>()?[0])
    }

    fn u16(&mut self) -> Result<u16, InvalidSnapshot> {
        Ok(u16::from_be_bytes(self.take()?))
    }

    fn u64(&mut self) -> Result<u64, InvalidSnapshot> {
        Ok(u64::from_be_bytes(self.take()?))
    }

    fn key(&mut self) -> Result<MemberPublicKey, InvalidSnapshot> {
        Ok(MemberPublicKey(self.take()?))
    }

    /// The bytes read so far, measured from `start`.
    fn read_since(&self, start: &'a [u8]) -> &'a [u8] {
        &start[..start.len() - self.0.len()]
    }
}

/// Sorts and drops duplicates, then checks the length.
fn canonical<T: Ord>(mut items: Vec<T>, max: usize) -> Result<Vec<T>, InvalidSnapshot> {
    items.sort_unstable();
    items.dedup();
    if items.len() > max {
        return Err(InvalidSnapshot::TooMany(items.len()));
    }
    Ok(items)
}

fn strictly_ascending<T: Ord>(items: &[T]) -> Result<(), InvalidSnapshot> {
    if items.windows(2).any(|w| w[0] >= w[1]) {
        return Err(InvalidSnapshot::NotCanonical);
    }
    Ok(())
}

/// A gated map's ACL: whether it is on, and the characters it admits, signed
/// by the owner or a manager.
///
/// Its canonical byte form ([`to_bytes`](Self::to_bytes)) is the signer's
/// public key, `version: u64` BE, `enabled: u8` (0 or 1), `count: u16` BE,
/// each character ID as `u64` BE ascending, then the 64-byte signature.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Acl {
    signer: MemberPublicKey,
    version: u64,
    enabled: bool,
    character_ids: Vec<u64>,
    signature: [u8; 64],
}

impl Acl {
    /// The most characters an ACL holds.
    pub const MAX_CHARACTERS: usize = 1000;

    const TAG: &[u8] = b"polarized acl v1\0";

    /// Signs an ACL with `key`. Sorts the characters and drops duplicates,
    /// then refuses more than [`MAX_CHARACTERS`](Self::MAX_CHARACTERS).
    pub fn sign(
        key: &MemberKey,
        version: u64,
        enabled: bool,
        character_ids: Vec<u64>,
    ) -> Result<Self, InvalidSnapshot> {
        let character_ids = canonical(character_ids, Self::MAX_CHARACTERS)?;
        let mut acl = Self {
            signer: key.public(),
            version,
            enabled,
            character_ids,
            signature: [0; 64],
        };
        acl.signature = key.sign(Self::TAG, &acl.body());
        Ok(acl)
    }

    pub fn signer(&self) -> MemberPublicKey {
        self.signer
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// Whether the ACL is on. While it is off, the map admits everyone in
    /// its access policy.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Ascending.
    pub fn character_ids(&self) -> &[u64] {
        &self.character_ids
    }

    /// Whether the ACL lists `character_id`.
    pub fn lists(&self, character_id: u64) -> bool {
        self.character_ids.binary_search(&character_id).is_ok()
    }

    fn body(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(43 + 8 * self.character_ids.len());
        out.extend_from_slice(&self.signer.0);
        out.extend_from_slice(&self.version.to_be_bytes());
        out.push(u8::from(self.enabled));
        out.extend_from_slice(&(self.character_ids.len() as u16).to_be_bytes());
        for id in &self.character_ids {
            out.extend_from_slice(&id.to_be_bytes());
        }
        out
    }

    /// The canonical byte form: the body, then the signature.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.body();
        out.extend_from_slice(&self.signature);
        out
    }

    /// Reads exactly one ACL in its canonical byte form and checks its
    /// signature.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InvalidSnapshot> {
        let mut r = Reader(bytes);
        let signer = r.key()?;
        let version = r.u64()?;
        let enabled = match r.u8()? {
            0 => false,
            1 => true,
            _ => return Err(InvalidSnapshot::NotCanonical),
        };
        let count = usize::from(r.u16()?);
        if count > Self::MAX_CHARACTERS {
            return Err(InvalidSnapshot::TooMany(count));
        }
        let character_ids = (0..count).map(|_| r.u64()).collect::<Result<Vec<_>, _>>()?;
        strictly_ascending(&character_ids)?;
        let body = r.read_since(bytes);
        let signature = read_signature(&mut r, signer, Self::TAG, body)?;
        Ok(Self {
            signer,
            version,
            enabled,
            character_ids,
            signature,
        })
    }
}

/// Reads the signature at the end of a snapshot, checks nothing follows it,
/// and checks it is `signer`'s over `tag` and `body`.
fn read_signature(
    r: &mut Reader<'_>,
    signer: MemberPublicKey,
    tag: &[u8],
    body: &[u8],
) -> Result<[u8; 64], InvalidSnapshot> {
    let signature = r.take::<64>()?;
    if !r.0.is_empty() {
        return Err(InvalidSnapshot::TrailingBytes);
    }
    if !signer.verify(tag, body, &signature) {
        return Err(InvalidSnapshot::BadSignature);
    }
    Ok(signature)
}

/// The managers of a gated map, signed by its owner.
///
/// Its canonical byte form ([`to_bytes`](Self::to_bytes)) is the signer's
/// public key, `version: u64` BE, `count: u8`, each manager's public key in
/// ascending order, then the 64-byte signature.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ManagersList {
    signer: MemberPublicKey,
    version: u64,
    managers: Vec<MemberPublicKey>,
    signature: [u8; 64],
}

impl ManagersList {
    /// The most managers a list holds.
    pub const MAX_MANAGERS: usize = 100;

    const TAG: &[u8] = b"polarized managers v1\0";

    /// Signs a managers list with `key`. Sorts the managers and drops
    /// duplicates, then refuses more than
    /// [`MAX_MANAGERS`](Self::MAX_MANAGERS).
    pub fn sign(
        key: &MemberKey,
        version: u64,
        managers: Vec<MemberPublicKey>,
    ) -> Result<Self, InvalidSnapshot> {
        let managers = canonical(managers, Self::MAX_MANAGERS)?;
        let mut list = Self {
            signer: key.public(),
            version,
            managers,
            signature: [0; 64],
        };
        list.signature = key.sign(Self::TAG, &list.body());
        Ok(list)
    }

    pub fn signer(&self) -> MemberPublicKey {
        self.signer
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// Ascending.
    pub fn managers(&self) -> &[MemberPublicKey] {
        &self.managers
    }

    pub fn contains(&self, key: MemberPublicKey) -> bool {
        self.managers.binary_search(&key).is_ok()
    }

    fn body(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(41 + 32 * self.managers.len());
        out.extend_from_slice(&self.signer.0);
        out.extend_from_slice(&self.version.to_be_bytes());
        out.push(self.managers.len() as u8);
        for key in &self.managers {
            out.extend_from_slice(&key.0);
        }
        out
    }

    /// The canonical byte form: the body, then the signature.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.body();
        out.extend_from_slice(&self.signature);
        out
    }

    /// Reads exactly one managers list in its canonical byte form and checks
    /// its signature.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InvalidSnapshot> {
        let mut r = Reader(bytes);
        let list = Self::read(&mut r)?;
        if !r.0.is_empty() {
            return Err(InvalidSnapshot::TrailingBytes);
        }
        Ok(list)
    }

    /// Reads one managers list from the front of `r`, checking its
    /// signature.
    fn read(r: &mut Reader<'_>) -> Result<Self, InvalidSnapshot> {
        let start = r.0;
        let signer = r.key()?;
        let version = r.u64()?;
        let count = usize::from(r.u8()?);
        if count > Self::MAX_MANAGERS {
            return Err(InvalidSnapshot::TooMany(count));
        }
        let managers = (0..count).map(|_| r.key()).collect::<Result<Vec<_>, _>>()?;
        strictly_ascending(&managers)?;
        let body = r.read_since(start);
        let signature = r.take::<64>()?;
        if !signer.verify(Self::TAG, body, &signature) {
            return Err(InvalidSnapshot::BadSignature);
        }
        Ok(Self {
            signer,
            version,
            managers,
            signature,
        })
    }
}

/// One link of a gated map's ownership chain: "ownership passes to key K",
/// signed by the owner before it.
///
/// The chain starts at the founding owner's public key, and link `n`
/// (counting from 1) follows link `n - 1`. A link carries the managers list
/// its signer had in force when it was signed, and K must be on it: that is
/// the list in force at the link it follows.
///
/// Its canonical byte form ([`to_bytes`](Self::to_bytes)) is the signer's
/// public key, `version: u64` BE, K, the managers list in its canonical
/// byte form, then the 64-byte signature.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Handover {
    signer: MemberPublicKey,
    version: u64,
    to: MemberPublicKey,
    managers: ManagersList,
    signature: [u8; 64],
}

impl Handover {
    const TAG: &[u8] = b"polarized handover v1\0";

    /// Signs link number `version` of the chain, handing ownership from
    /// `key` to `to`. Refuses unless `managers` is `key`'s own list and
    /// holds `to`.
    pub fn sign(
        key: &MemberKey,
        version: u64,
        to: MemberPublicKey,
        managers: ManagersList,
    ) -> Result<Self, InvalidSnapshot> {
        let mut link = Self {
            signer: key.public(),
            version,
            to,
            managers,
            signature: [0; 64],
        };
        link.check()?;
        link.signature = key.sign(Self::TAG, &link.body());
        Ok(link)
    }

    fn check(&self) -> Result<(), InvalidSnapshot> {
        if self.managers.signer != self.signer || !self.managers.contains(self.to) {
            return Err(InvalidSnapshot::NotAManager);
        }
        Ok(())
    }

    /// The owner handing ownership over.
    pub fn signer(&self) -> MemberPublicKey {
        self.signer
    }

    /// The link's place in the chain, counting from 1.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The key ownership passes to.
    pub fn to(&self) -> MemberPublicKey {
        self.to
    }

    /// The managers list in force when the link was signed.
    pub fn managers(&self) -> &ManagersList {
        &self.managers
    }

    fn body(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.signer.0);
        out.extend_from_slice(&self.version.to_be_bytes());
        out.extend_from_slice(&self.to.0);
        out.extend_from_slice(&self.managers.to_bytes());
        out
    }

    /// The canonical byte form: the body, then the signature.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.body();
        out.extend_from_slice(&self.signature);
        out
    }

    /// Reads exactly one link in its canonical byte form and checks its
    /// signature, and that of the managers list it carries.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InvalidSnapshot> {
        let mut r = Reader(bytes);
        let signer = r.key()?;
        let version = r.u64()?;
        let to = r.key()?;
        let managers = ManagersList::read(&mut r)?;
        let body = r.read_since(bytes);
        let signature = read_signature(&mut r, signer, Self::TAG, body)?;
        let link = Self {
            signer,
            version,
            to,
            managers,
            signature,
        };
        link.check()?;
        Ok(link)
    }
}

/// Who owns a gated map, as its ownership chain resolves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ownership {
    /// This key, at the end of the chain.
    Owned(MemberPublicKey),
    /// Two different links follow the one handing ownership to this key, so
    /// owner actions are frozen: nobody can change the managers, and this
    /// key's signatures count only as far as it is a manager.
    Forked(MemberPublicKey),
}

/// Merging roles founded by a different owner key, so of another map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DifferentFoundingOwner;

impl fmt::Display for DifferentFoundingOwner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("these roles belong to a map with another founding owner")
    }
}

impl std::error::Error for DifferentFoundingOwner {}

/// The signed snapshots one member holds for a gated map, and the owner,
/// managers and ACL they resolve to.
///
/// It keeps every handover, and each signer's latest managers list and
/// latest ACL: the highest version, ties broken by the greater canonical
/// bytes. So what it holds, and what it resolves to, depend only on the
/// snapshots put in and never on their order, and putting in an older
/// snapshot changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapRoles {
    founding_owner: MemberPublicKey,
    /// Keyed by canonical bytes.
    handovers: BTreeMap<Vec<u8>, Handover>,
    managers: BTreeMap<MemberPublicKey, ManagersList>,
    acls: BTreeMap<MemberPublicKey, Acl>,
}

/// Which of two snapshots of one kind wins: the higher version, then the
/// greater canonical bytes.
fn later(version: u64, bytes: Vec<u8>, than_version: u64, than_bytes: Vec<u8>) -> bool {
    (version, bytes) > (than_version, than_bytes)
}

impl MapRoles {
    /// The roles of a map founded by `founding_owner`, with no snapshots.
    pub fn new(founding_owner: MemberPublicKey) -> Self {
        Self {
            founding_owner,
            handovers: BTreeMap::new(),
            managers: BTreeMap::new(),
            acls: BTreeMap::new(),
        }
    }

    pub fn founding_owner(&self) -> MemberPublicKey {
        self.founding_owner
    }

    /// Keeps a link of the ownership chain. Returns whether it was new.
    pub fn insert_handover(&mut self, link: Handover) -> bool {
        let bytes = link.to_bytes();
        if self.handovers.contains_key(&bytes) {
            return false;
        }
        self.handovers.insert(bytes, link);
        true
    }

    /// Keeps a managers list if it is its signer's latest. Returns whether
    /// it was kept.
    pub fn insert_managers(&mut self, list: ManagersList) -> bool {
        if let Some(held) = self.managers.get(&list.signer)
            && !later(list.version, list.to_bytes(), held.version, held.to_bytes())
        {
            return false;
        }
        self.managers.insert(list.signer, list);
        true
    }

    /// Keeps an ACL if it is its signer's latest. Returns whether it was
    /// kept.
    pub fn insert_acl(&mut self, acl: Acl) -> bool {
        if let Some(held) = self.acls.get(&acl.signer)
            && !later(acl.version, acl.to_bytes(), held.version, held.to_bytes())
        {
            return false;
        }
        self.acls.insert(acl.signer, acl);
        true
    }

    /// Puts in every snapshot `other` holds. Returns whether any was kept.
    pub fn merge(&mut self, other: &MapRoles) -> Result<bool, DifferentFoundingOwner> {
        if other.founding_owner != self.founding_owner {
            return Err(DifferentFoundingOwner);
        }
        let mut changed = false;
        for link in other.handovers.values() {
            changed |= self.insert_handover(link.clone());
        }
        for list in other.managers.values() {
            changed |= self.insert_managers(list.clone());
        }
        for acl in other.acls.values() {
            changed |= self.insert_acl(acl.clone());
        }
        Ok(changed)
    }

    /// Every link held, to send to a peer.
    pub fn handovers(&self) -> impl Iterator<Item = &Handover> {
        self.handovers.values()
    }

    /// Each signer's latest managers list, to send to a peer.
    pub fn managers_lists(&self) -> impl Iterator<Item = &ManagersList> {
        self.managers.values()
    }

    /// Each signer's latest ACL, to send to a peer.
    pub fn acls(&self) -> impl Iterator<Item = &Acl> {
        self.acls.values()
    }

    /// Follows the chain from the founding owner: link `n` counts if its
    /// signer owns the map after link `n - 1`. Returns the ownership, and
    /// the managers list in force by the chain alone: the one the last link
    /// carried, or while forked, the lowest-version one the forking links
    /// carried.
    fn chain(&self) -> (Ownership, Option<&ManagersList>) {
        let mut owner = self.founding_owner;
        let mut carried = None;
        for version in 1.. {
            let mut next = self
                .handovers
                .values()
                .filter(|link| link.version == version && link.signer == owner);
            let Some(first) = next.next() else {
                return (Ownership::Owned(owner), carried);
            };
            let forks: Vec<&Handover> = next.filter(|link| link.to != first.to).collect();
            if !forks.is_empty() {
                let before = std::iter::once(first)
                    .chain(forks)
                    .map(|link| &link.managers)
                    .min_by_key(|list| (list.version, list.to_bytes()));
                return (Ownership::Forked(owner), before);
            }
            owner = first.to;
            carried = Some(&first.managers);
        }
        unreachable!("a chain can't hold u64::MAX links")
    }

    pub fn ownership(&self) -> Ownership {
        self.chain().0
    }

    /// The current owner, or `None` while the chain is forked.
    pub fn owner(&self) -> Option<MemberPublicKey> {
        match self.ownership() {
            Ownership::Owned(owner) => Some(owner),
            Ownership::Forked(_) => None,
        }
    }

    /// The managers list in force: the current owner's latest, or if it has
    /// signed none, the one the last handover carried. While the chain is
    /// forked, the latest from before the fork.
    fn managers_list(&self) -> Option<&ManagersList> {
        match self.chain() {
            (Ownership::Owned(owner), carried) => self.managers.get(&owner).or(carried),
            (Ownership::Forked(_), before) => before,
        }
    }

    /// The current managers, ascending.
    pub fn managers(&self) -> &[MemberPublicKey] {
        self.managers_list().map_or(&[], ManagersList::managers)
    }

    /// The ACL in force: the highest-version one whose signer is the
    /// current owner or a current manager, ties broken by the greater
    /// canonical bytes. `None` if there is none, and the map admits
    /// everyone in its access policy.
    pub fn acl(&self) -> Option<&Acl> {
        let owner = self.owner();
        let managers = self.managers_list();
        self.acls
            .values()
            .filter(|acl| {
                Some(acl.signer) == owner || managers.is_some_and(|m| m.contains(acl.signer))
            })
            .max_by_key(|acl| (acl.version, acl.to_bytes()))
    }
}
