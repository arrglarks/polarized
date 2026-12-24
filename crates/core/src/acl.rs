//! A gated map's ACL, homes, owner and managers (ADR 0018), as signed
//! snapshots.
//!
//! Each member has a [`SigningKey`] for each gated map. Five kinds of signed
//! snapshot carry the roles and what they control, each with its whole list
//! and a version number:
//!
//! - a [`Handover`] is one link of the ownership chain, which starts at the
//!   founding owner's public key;
//! - a [`ManagersList`] is the managers, signed by the owner;
//! - an [`Acl`] is the characters the map admits, signed by the owner or a
//!   manager;
//! - a [`HomeList`] is the map's homes, signed by the owner or a manager;
//! - [`CarriedHomes`] are the homes in force at a handover, signed by the
//!   owner handing over, for the link that does.
//!
//! Each has one canonical byte form ([`Acl::to_bytes`] and the like): its
//! body, then the signature over a tag for its kind and that body. Reading
//! one back checks the signature, so a snapshot in hand is always signed by
//! its [`signer`](Acl::signer). [`MapRoles`] keeps the snapshots a member
//! knows, merges a peer's into them, and resolves the current owner, the
//! managers, and the ACL and homes in force. None of this is in the shared
//! document, though a signer also copies the homes there for old clients.
//!
//! A [`MemberBinding`] ties a member's key to its onion address, so the app
//! can name a key by that member's characters. [`RoleSnapshots`] is what a
//! member keeps and passes on: its [`MapRoles`] and the bindings, bounded,
//! each entry as a [`Snapshot`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ed25519_dalek::{Signature, Signer, SigningKey as Ed25519Key, VerifyingKey};

use crate::map::MapId;

mod home_list;

pub use home_list::{CarriedHomes, HomeList};
use home_list::{LinkId, link_id};

/// A member's signing key for one gated map: a new keypair, made once per
/// member per map and never used for another map (ADR 0003).
///
/// It is secret. Its [`public`](Self::public) half is what the owner, the
/// managers and the ACL's signers are known by.
#[derive(Clone)]
pub struct SigningKey(Ed25519Key);

impl SigningKey {
    /// A new key from the OS random number source.
    pub fn generate() -> Self {
        let mut secret = [0u8; 32];
        getrandom::fill(&mut secret).expect("the OS random number source failed");
        Self::from_bytes(secret)
    }

    /// The key from its 32 secret bytes, as [`to_bytes`](Self::to_bytes)
    /// gave them.
    pub fn from_bytes(secret: [u8; 32]) -> Self {
        Self(Ed25519Key::from_bytes(&secret))
    }

    /// The 32 secret bytes, for the member's local map record.
    pub fn to_bytes(&self) -> [u8; 32] {
        self.0.to_bytes()
    }

    pub fn public(&self) -> SigningPublicKey {
        SigningPublicKey(self.0.verifying_key().to_bytes())
    }

    fn sign(&self, tag: &[u8], body: &[u8]) -> [u8; 64] {
        self.0.sign(&message(tag, body)).to_bytes()
    }
}

impl fmt::Debug for SigningKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SigningKey").field(&self.public()).finish()
    }
}

/// The public half of a [`SigningKey`]: 32 bytes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SigningPublicKey([u8; 32]);

impl SigningPublicKey {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn to_bytes(self) -> [u8; 32] {
        self.0
    }

    /// The key as 64 lowercase hex digits: how the UI names it.
    pub fn to_hex(self) -> String {
        crate::hex::to_hex(&self.0)
    }

    /// Reads a key [`to_hex`](Self::to_hex) wrote, in either case. `None`
    /// unless `text` is 64 hex digits.
    pub fn from_hex(text: &str) -> Option<Self> {
        Some(Self(crate::hex::from_hex(text)?.try_into().ok()?))
    }

    /// Whether `signature` is this key's, over `tag` and `body`.
    fn verify(self, tag: &[u8], body: &[u8], signature: &[u8; 64]) -> bool {
        VerifyingKey::from_bytes(&self.0).is_ok_and(|key| {
            key.verify_strict(&message(tag, body), &Signature::from_bytes(signature))
                .is_ok()
        })
    }
}

impl fmt::Debug for SigningPublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SigningPublicKey(")?;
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
    /// A list of homes holding a duplicate, or read bytes with a list
    /// unsorted or holding one, or a flag that is neither 0 nor 1.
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
    /// A home list to sign on top of one whose version a manager inflated,
    /// leaving no room for later ones. Nothing newer can be signed until
    /// the owner removes that manager.
    NoLaterVersion,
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
            Self::NoLaterVersion => f.write_str(
                "the list in force has a version number that leaves no room for a later one",
            ),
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

    fn key(&mut self) -> Result<SigningPublicKey, InvalidSnapshot> {
        Ok(SigningPublicKey(self.take()?))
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
    signer: SigningPublicKey,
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
        key: &SigningKey,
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

    pub fn signer(&self) -> SigningPublicKey {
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
        let acl = Self::read(&mut r)?;
        if !r.0.is_empty() {
            return Err(InvalidSnapshot::TrailingBytes);
        }
        Ok(acl)
    }

    /// Reads one ACL from the front of `r`, checking its signature.
    fn read(r: &mut Reader<'_>) -> Result<Self, InvalidSnapshot> {
        let start = r.0;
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
        let body = r.read_since(start);
        let signature = r.take::<64>()?;
        if !signer.verify(Self::TAG, body, &signature) {
            return Err(InvalidSnapshot::BadSignature);
        }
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
    signer: SigningPublicKey,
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
    signer: SigningPublicKey,
    version: u64,
    managers: Vec<SigningPublicKey>,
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
        key: &SigningKey,
        version: u64,
        managers: Vec<SigningPublicKey>,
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

    pub fn signer(&self) -> SigningPublicKey {
        self.signer
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// Ascending.
    pub fn managers(&self) -> &[SigningPublicKey] {
        &self.managers
    }

    pub fn contains(&self, key: SigningPublicKey) -> bool {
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
/// the list in force at the link it follows. It also carries the ACL its
/// signer had in force, if any, whoever signed that ACL: the signer
/// endorses it, so it stays in force after the handover until a newer one
/// supersedes it, though its own signer may no longer be owner or manager.
///
/// Its canonical byte form ([`to_bytes`](Self::to_bytes)) is the signer's
/// public key, `version: u64` BE, K, the managers list in its canonical
/// byte form, `has_acl: u8` (0 or 1), the ACL in its canonical byte form if
/// `has_acl` is 1, then the 64-byte signature.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Handover {
    signer: SigningPublicKey,
    version: u64,
    to: SigningPublicKey,
    managers: ManagersList,
    /// Boxed: most snapshots kept are bindings, far smaller.
    acl: Option<Box<Acl>>,
    signature: [u8; 64],
}

impl Handover {
    const TAG: &[u8] = b"polarized handover v1\0";

    /// Signs link number `version` of the chain, handing ownership from
    /// `key` to `to`, carrying `acl`, the ACL in force. Refuses unless
    /// `managers` is `key`'s own list and holds `to`.
    pub fn sign(
        key: &SigningKey,
        version: u64,
        to: SigningPublicKey,
        managers: ManagersList,
        acl: Option<Acl>,
    ) -> Result<Self, InvalidSnapshot> {
        let mut link = Self {
            signer: key.public(),
            version,
            to,
            managers,
            acl: acl.map(Box::new),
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
    pub fn signer(&self) -> SigningPublicKey {
        self.signer
    }

    /// The link's place in the chain, counting from 1.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The key ownership passes to.
    pub fn to(&self) -> SigningPublicKey {
        self.to
    }

    /// The managers list in force when the link was signed.
    pub fn managers(&self) -> &ManagersList {
        &self.managers
    }

    /// The ACL in force when the link was signed, if there was one.
    pub fn acl(&self) -> Option<&Acl> {
        self.acl.as_deref()
    }

    fn body(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.signer.0);
        out.extend_from_slice(&self.version.to_be_bytes());
        out.extend_from_slice(&self.to.0);
        out.extend_from_slice(&self.managers.to_bytes());
        match &self.acl {
            None => out.push(0),
            Some(acl) => {
                out.push(1);
                out.extend_from_slice(&acl.to_bytes());
            }
        }
        out
    }

    /// The canonical byte form: the body, then the signature.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.body();
        out.extend_from_slice(&self.signature);
        out
    }

    /// Reads exactly one link in its canonical byte form and checks its
    /// signature, and those of the managers list and ACL it carries.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InvalidSnapshot> {
        let mut r = Reader(bytes);
        let signer = r.key()?;
        let version = r.u64()?;
        let to = r.key()?;
        let managers = ManagersList::read(&mut r)?;
        let acl = match r.u8()? {
            0 => None,
            1 => Some(Box::new(Acl::read(&mut r)?)),
            _ => return Err(InvalidSnapshot::NotCanonical),
        };
        let body = r.read_since(bytes);
        let signature = read_signature(&mut r, signer, Self::TAG, body)?;
        let link = Self {
            signer,
            version,
            to,
            managers,
            acl,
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
    Owned(SigningPublicKey),
    /// Two different links follow the one handing ownership to this key, so
    /// owner actions are frozen: nobody can change the managers or hand
    /// ownership over. This key can still sign ACLs, as the managers can, so
    /// the ACL stays editable and the one in force doesn't vanish.
    Forked(SigningPublicKey),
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
/// managers, ACL and homes they resolve to.
///
/// It keeps every handover, and each signer's latest managers list, ACL,
/// home list and homes carried by each link: the highest version, ties
/// broken by the greater canonical bytes. So what it holds, and what it
/// resolves to, depend only on the snapshots put in and never on their
/// order, and putting in an older snapshot changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapRoles {
    founding_owner: SigningPublicKey,
    /// Keyed by canonical bytes.
    handovers: BTreeMap<Vec<u8>, Handover>,
    managers: BTreeMap<SigningPublicKey, ManagersList>,
    acls: BTreeMap<SigningPublicKey, Acl>,
    homes: BTreeMap<SigningPublicKey, HomeList>,
    /// Keyed by the link that carried them and their signer, who may not be
    /// the link's.
    carried_homes: BTreeMap<(LinkId, SigningPublicKey), CarriedHomes>,
}

/// Which of two snapshots of one kind wins: the higher version, then the
/// greater canonical bytes.
fn later(version: u64, bytes: Vec<u8>, than_version: u64, than_bytes: Vec<u8>) -> bool {
    (version, bytes) > (than_version, than_bytes)
}

impl MapRoles {
    /// The most links of the ownership chain that count. Ownership can't be
    /// handed over a 65th time; a group that needs to moves to a new map.
    pub const MAX_HANDOVERS: usize = 64;

    /// The roles of a map founded by `founding_owner`, with no snapshots.
    pub fn new(founding_owner: SigningPublicKey) -> Self {
        Self {
            founding_owner,
            handovers: BTreeMap::new(),
            managers: BTreeMap::new(),
            acls: BTreeMap::new(),
            homes: BTreeMap::new(),
            carried_homes: BTreeMap::new(),
        }
    }

    pub fn founding_owner(&self) -> SigningPublicKey {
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

    /// Keeps a home list if it is its signer's latest. Returns whether it
    /// was kept.
    pub fn insert_homes(&mut self, list: HomeList) -> bool {
        if let Some(held) = self.homes.get(&list.signer())
            && !later(
                list.version(),
                list.to_bytes(),
                held.version(),
                held.to_bytes(),
            )
        {
            return false;
        }
        self.homes.insert(list.signer(), list);
        true
    }

    /// Keeps the homes a link carried if they are the latest its signer
    /// signed for that link. Returns whether they were kept.
    pub fn insert_carried_homes(&mut self, carried: CarriedHomes) -> bool {
        let key = (carried.link(), carried.signer());
        if let Some(held) = self.carried_homes.get(&key)
            && !later(
                carried.list().version(),
                carried.to_bytes(),
                held.list().version(),
                held.to_bytes(),
            )
        {
            return false;
        }
        self.carried_homes.insert(key, carried);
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
        for list in other.homes.values() {
            changed |= self.insert_homes(list.clone());
        }
        for carried in other.carried_homes.values() {
            changed |= self.insert_carried_homes(carried.clone());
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
    /// signer owns the map after link `n - 1`, up to
    /// [`MAX_HANDOVERS`](Self::MAX_HANDOVERS) links. Stops at a fork: two
    /// links from the same owner to different keys.
    fn chain(&self) -> Chain<'_> {
        let mut owner = self.founding_owner;
        let mut links: Vec<&Handover> = Vec::new();
        for version in 1..=Self::MAX_HANDOVERS as u64 {
            let mut next = self
                .handovers
                .values()
                .filter(|link| link.version == version && link.signer == owner);
            let Some(first) = next.next() else {
                break;
            };
            links.push(first);
            if let Some(fork) = next.find(|link| link.to != first.to) {
                links.push(fork);
                return Chain {
                    ownership: Ownership::Forked(owner),
                    links,
                };
            }
            owner = first.to;
        }
        Chain {
            ownership: Ownership::Owned(owner),
            links,
        }
    }

    pub fn ownership(&self) -> Ownership {
        self.chain().ownership
    }

    /// The current owner, or `None` while the chain is forked.
    pub fn owner(&self) -> Option<SigningPublicKey> {
        match self.ownership() {
            Ownership::Owned(owner) => Some(owner),
            Ownership::Forked(_) => None,
        }
    }

    /// Whether `key` is the current owner: it may change the managers and
    /// hand ownership over. Nobody is while the chain is forked.
    pub fn is_owner(&self, key: SigningPublicKey) -> bool {
        self.owner() == Some(key)
    }

    /// Whether ACLs and home lists `key` signs count: it is the current
    /// owner, the key the chain forked at, or a current manager.
    pub fn may_sign_acl(&self, key: SigningPublicKey) -> bool {
        self.may_sign_acl_in(&self.chain(), key)
    }

    fn may_sign_acl_in(&self, chain: &Chain<'_>, key: SigningPublicKey) -> bool {
        key == chain.last_owner() || self.managers_in(chain).is_some_and(|m| m.contains(key))
    }

    /// The managers list in force: the current owner's latest, or if it has
    /// signed none, the one the last handover carried. While the chain is
    /// forked, the lowest-version one the forking links carried: owner
    /// actions are frozen, so no list counts that the fork-point key signed
    /// later, and of the two it signed when forking, the earlier is the
    /// safe choice, since the later may be one a stolen key signed to put
    /// itself or an accomplice on the list.
    fn managers_in<'a>(&'a self, chain: &Chain<'a>) -> Option<&'a ManagersList> {
        let mut carried = chain.links.iter().map(|link| &link.managers);
        match chain.ownership {
            Ownership::Owned(owner) => self.managers.get(&owner).or(carried.next_back()),
            Ownership::Forked(_) => {
                let forking = carried.rev().take(2);
                forking.min_by_key(|list| (list.version, list.to_bytes()))
            }
        }
    }

    /// The current managers, ascending.
    pub fn managers(&self) -> &[SigningPublicKey] {
        self.managers_in(&self.chain())
            .map_or(&[], ManagersList::managers)
    }

    /// The ACL in force: the highest-version one, ties broken by the
    /// greater canonical bytes, among those signed by a key that
    /// [may sign](Self::may_sign_acl) one, and the one the latest link
    /// carried (either forking link's, while forked). `None` if there is
    /// none, and the map admits everyone in its access policy.
    ///
    /// A carried ACL counts while its signer may sign one, or was an owner
    /// on the chain: the old owner's ACL stays in force after a handover,
    /// but a manager's that the new owner removed is void, as everything
    /// else that manager signed.
    pub fn acl(&self) -> Option<&Acl> {
        let chain = self.chain();
        let last = match chain.ownership {
            Ownership::Owned(_) => 1,
            Ownership::Forked(_) => 2,
        };
        let may_sign = |key| self.may_sign_acl_in(&chain, key);
        let was_owner = |key| chain.links.iter().any(|link| link.signer == key);
        let signed = self.acls.values().filter(|acl| may_sign(acl.signer));
        let carried = (chain.links.iter().rev().take(last))
            .filter_map(|link| link.acl())
            .filter(|acl| may_sign(acl.signer) || was_owner(acl.signer));
        (signed.chain(carried)).max_by_key(|acl| (acl.version, acl.to_bytes()))
    }

    /// The signed home list in force: the highest-version one, ties broken
    /// by the greater canonical bytes, among those signed by a key that
    /// [may sign](Self::may_sign_acl) one, and the homes carried by the
    /// link that made the current owner (or the key the chain forked at)
    /// the owner. `None` if none counts: the homes are then those in the
    /// shared document.
    ///
    /// Carried homes count only until that owner has signed a list of its
    /// own as the owner. From then on nothing more the previous owner signs
    /// for the link has any effect, whatever its version.
    pub fn homes(&self) -> Option<&HomeList> {
        let chain = self.chain();
        let carried = self.carried_homes_in(&chain).map(CarriedHomes::list);
        (self.signers_homes_in(&chain).chain(carried))
            .max_by_key(|list| (list.version(), list.to_bytes()))
    }

    /// The home lists held, those a link carried included, whose signer
    /// [may sign](Self::may_sign_acl) one.
    fn signers_homes_in(&self, chain: &Chain<'_>) -> impl Iterator<Item = &HomeList> {
        let carried = self.carried_homes.values().map(CarriedHomes::list);
        (self.homes.values().chain(carried))
            .filter(|list| self.may_sign_acl_in(chain, list.signer()))
    }

    /// The homes carried to the current owner, while they count.
    fn carried_homes_in(&self, chain: &Chain<'_>) -> Option<&CarriedHomes> {
        let link = chain.owner_link()?;
        if self.has_signed_homes_as_owner(chain) {
            return None;
        }
        self.carried_homes.get(&(link_id(link), link.signer))
    }

    /// Whether the last owner on `chain` has signed a home list since it
    /// became the owner.
    fn has_signed_homes_as_owner(&self, chain: &Chain<'_>) -> bool {
        self.homes
            .get(&chain.last_owner())
            .is_some_and(|list| list.handovers() >= chain.handovers())
    }

    /// Whether `key`'s member should sign the homes in force now, without
    /// being asked: it may sign them, and either no signed list counts yet,
    /// or ownership was handed to it and it hasn't signed them as the owner.
    pub fn owes_homes(&self, key: SigningPublicKey) -> bool {
        let chain = self.chain();
        let new_owner = key == chain.last_owner()
            && chain.owner_link().is_some()
            && !self.has_signed_homes_as_owner(&chain);
        new_owner || (self.may_sign_acl_in(&chain, key) && self.homes().is_none())
    }

    /// Whether ownership was handed to `key`, which has signed no homes as
    /// the owner yet, without the homes the handover carried: a client from
    /// before signed homes passes on the one and not the other.
    pub fn lacks_carried_homes(&self, key: SigningPublicKey) -> bool {
        let chain = self.chain();
        key == chain.last_owner()
            && chain.owner_link().is_some()
            && !self.has_signed_homes_as_owner(&chain)
            && self.carried_homes_in(&chain).is_none()
    }

    /// Drops every snapshot that doesn't count: links off the chain, every
    /// managers list but the current owner's (none while forked), ACLs and
    /// home lists whose signer [may not sign](Self::may_sign_acl) one, and
    /// carried homes but those of the current owner's link while they count.
    fn prune(&mut self) {
        // A link's signer may sign again, once a fork takes the link back
        // or it is made a manager. The list it carried is then one of its
        // own like any other.
        let carried: Vec<HomeList> = (self.carried_homes.values())
            .map(|carried| carried.list().clone())
            .collect();
        for list in carried {
            self.insert_homes(list);
        }
        let chain = self.chain();
        let carried = self
            .carried_homes_in(&chain)
            .map(|carried| (carried.link(), carried.signer()));
        let void_homes: Vec<SigningPublicKey> = (self.homes.keys().copied())
            .filter(|signer| !self.may_sign_acl_in(&chain, *signer))
            .collect();
        let links: BTreeSet<Vec<u8>> = chain.links.iter().map(|l| l.to_bytes()).collect();
        let ownership = chain.ownership;
        let void: Vec<SigningPublicKey> = (self.acls.keys().copied())
            .filter(|signer| !self.may_sign_acl_in(&chain, *signer))
            .collect();
        self.handovers.retain(|bytes, _| links.contains(bytes));
        match ownership {
            Ownership::Owned(owner) => self.managers.retain(|signer, _| *signer == owner),
            Ownership::Forked(_) => self.managers.clear(),
        }
        for signer in void {
            self.acls.remove(&signer);
        }
        for signer in void_homes {
            self.homes.remove(&signer);
        }
        self.carried_homes.retain(|key, _| Some(*key) == carried);
    }
}

/// The links of the ownership chain that count, in order, and the
/// ownership they give. While forked, the last two are the forking links.
struct Chain<'a> {
    ownership: Ownership,
    links: Vec<&'a Handover>,
}

impl<'a> Chain<'a> {
    /// The current owner, or the key the chain forked at.
    fn last_owner(&self) -> SigningPublicKey {
        let (Ownership::Owned(last) | Ownership::Forked(last)) = self.ownership;
        last
    }

    /// How many links it took to get to [`last_owner`](Self::last_owner):
    /// the forking ones don't count.
    fn handovers(&self) -> usize {
        match self.ownership {
            Ownership::Owned(_) => self.links.len(),
            Ownership::Forked(_) => self.links.len() - 2,
        }
    }

    /// The link that made [`last_owner`](Self::last_owner) the owner.
    /// `None` if it founded the map.
    fn owner_link(&self) -> Option<&'a Handover> {
        self.links[..self.handovers()].last().copied()
    }
}

/// A member's signing key for a gated map bound to its onion address there,
/// signed by that key, so the app can show a role through the member's
/// characters on the roster (ADR 0018).
///
/// The onion address is given as its service's 32-byte public key. A
/// binding only shows that the key's holder claims the address: a member
/// can sign one for an address that isn't its own. A peer checks the one
/// each member presents for itself in the handshake against the address it
/// connected with, but bindings passed on from others aren't checked that
/// way, so an address can have more than one key claiming it.
///
/// Its canonical byte form ([`to_bytes`](Self::to_bytes)) is the signer's
/// public key, the map ID, the onion service's public key, then the 64-byte
/// signature.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MemberBinding {
    signer: SigningPublicKey,
    map_id: MapId,
    onion_key: [u8; 32],
    signature: [u8; 64],
}

impl MemberBinding {
    /// The length of the canonical byte form.
    pub const BYTES: usize = 32 + 16 + 32 + 64;

    const TAG: &[u8] = b"polarized binding v1\0";

    pub fn sign(key: &SigningKey, map_id: MapId, onion_key: [u8; 32]) -> Self {
        let mut binding = Self {
            signer: key.public(),
            map_id,
            onion_key,
            signature: [0; 64],
        };
        binding.signature = key.sign(Self::TAG, &binding.body());
        binding
    }

    pub fn signer(&self) -> SigningPublicKey {
        self.signer
    }

    pub fn map_id(&self) -> MapId {
        self.map_id
    }

    /// The public key of the onion service the signer claims.
    pub fn onion_key(&self) -> [u8; 32] {
        self.onion_key
    }

    fn body(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(80);
        out.extend_from_slice(&self.signer.0);
        out.extend_from_slice(&self.map_id.0);
        out.extend_from_slice(&self.onion_key);
        out
    }

    /// The canonical byte form: the body, then the signature.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.body();
        out.extend_from_slice(&self.signature);
        out
    }

    /// Reads exactly one binding in its canonical byte form and checks its
    /// signature.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InvalidSnapshot> {
        let mut r = Reader(bytes);
        let signer = r.key()?;
        let map_id = MapId(r.take()?);
        let onion_key = r.take()?;
        let body = r.read_since(bytes);
        let signature = read_signature(&mut r, signer, Self::TAG, body)?;
        Ok(Self {
            signer,
            map_id,
            onion_key,
            signature,
        })
    }
}

/// Any one of the signed things a member keeps for a gated map and passes
/// on to its peers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Snapshot {
    Handover(Handover),
    Managers(ManagersList),
    Acl(Acl),
    Binding(MemberBinding),
    Homes(HomeList),
    CarriedHomes(CarriedHomes),
}

const KIND_HANDOVER: u8 = 0;
const KIND_MANAGERS: u8 = 1;
const KIND_ACL: u8 = 2;
const KIND_BINDING: u8 = 3;
// Clients from before signed homes skip these two.
const KIND_HOMES: u8 = 4;
const KIND_CARRIED_HOMES: u8 = 5;

/// The longest canonical form of each kind.
const MAX_ACL_BYTES: usize = 32 + 8 + 1 + 2 + 8 * Acl::MAX_CHARACTERS + 64;
const MAX_MANAGERS_BYTES: usize = 32 + 8 + 1 + 32 * ManagersList::MAX_MANAGERS + 64;
const MAX_HANDOVER_BYTES: usize = 32 + 8 + 32 + MAX_MANAGERS_BYTES + 1 + MAX_ACL_BYTES + 64;

const fn max(a: usize, b: usize) -> usize {
    if a > b { a } else { b }
}

impl Snapshot {
    /// One byte for its kind (0 handover, 1 managers list, 2 ACL,
    /// 3 binding, 4 home list, 5 carried homes), then its canonical byte
    /// form.
    pub fn to_bytes(&self) -> Vec<u8> {
        let (kind, bytes) = match self {
            Snapshot::Handover(s) => (KIND_HANDOVER, s.to_bytes()),
            Snapshot::Managers(s) => (KIND_MANAGERS, s.to_bytes()),
            Snapshot::Acl(s) => (KIND_ACL, s.to_bytes()),
            Snapshot::Binding(s) => (KIND_BINDING, s.to_bytes()),
            Snapshot::Homes(s) => (KIND_HOMES, s.to_bytes()),
            Snapshot::CarriedHomes(s) => (KIND_CARRIED_HOMES, s.to_bytes()),
        };
        let mut out = Vec::with_capacity(1 + bytes.len());
        out.push(kind);
        out.extend_from_slice(&bytes);
        out
    }

    /// Reads what [`to_bytes`](Self::to_bytes) wrote, checking signatures.
    /// An unknown kind is [`InvalidSnapshot::NotCanonical`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InvalidSnapshot> {
        let (&kind, rest) = bytes.split_first().ok_or(InvalidSnapshot::Truncated)?;
        Ok(match kind {
            KIND_HANDOVER => Snapshot::Handover(Handover::from_bytes(rest)?),
            KIND_MANAGERS => Snapshot::Managers(ManagersList::from_bytes(rest)?),
            KIND_ACL => Snapshot::Acl(Acl::from_bytes(rest)?),
            KIND_BINDING => Snapshot::Binding(MemberBinding::from_bytes(rest)?),
            KIND_HOMES => Snapshot::Homes(HomeList::from_bytes(rest)?),
            KIND_CARRIED_HOMES => Snapshot::CarriedHomes(CarriedHomes::from_bytes(rest)?),
            _ => return Err(InvalidSnapshot::NotCanonical),
        })
    }
}

/// What one member keeps for a gated map with an owner key: its
/// [`MapRoles`] and the members' [`MemberBinding`]s, bounded so that no
/// member can make the others store or pass on more than
/// [`MAX_ENTRIES_BYTES`](Self::MAX_ENTRIES_BYTES).
///
/// After every change it keeps only what counts now or could count again:
///
/// - the links of the ownership chain, up to
///   [`MAX_HANDOVERS`](Self::MAX_HANDOVERS) of them, and where it forks,
///   two of the forking links, each with the ACL it carries;
/// - the current owner's latest managers list;
/// - the latest ACL of each key that
///   [may sign](MapRoles::may_sign_acl) one: the current owner (or the key
///   the chain forked at) and each current manager (a
///   manager's is kept, though an older one than another's, so that it is
///   in force again if the other is removed), and the latest home list of
///   each of them;
/// - the homes carried to the current owner, until it signs its own
///   ([`MapRoles::homes`]);
/// - one binding per key, at most [`MAX_BINDINGS`](Self::MAX_BINDINGS),
///   those keys first, then by key.
///
/// So a snapshot signed by a stranger, or by a manager since removed, is
/// dropped, and a removed manager who is made one again signs anew. What it
/// keeps depends only on the snapshots put in, not on their order, as long
/// as a snapshot and whatever makes it count come in one
/// [`merge`](Self::merge), which is how peers send them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleSnapshots {
    map_id: MapId,
    roles: MapRoles,
    bindings: BTreeMap<SigningPublicKey, MemberBinding>,
}

/// The two did not come from the same map: another map ID or another
/// founding owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DifferentMap;

impl fmt::Display for DifferentMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("these snapshots belong to another map")
    }
}

impl std::error::Error for DifferentMap {}

impl RoleSnapshots {
    /// The most links of the ownership chain kept.
    pub const MAX_HANDOVERS: usize = MapRoles::MAX_HANDOVERS;
    /// The most bindings kept.
    pub const MAX_BINDINGS: usize = 1000;
    /// The most entries [`to_entries`](Self::to_entries) gives: the chain
    /// and a fork link, one managers list, an ACL and a home list from the
    /// owner and each manager, one set of carried homes, and the bindings.
    pub const MAX_ENTRIES: usize =
        Self::MAX_HANDOVERS + 1 + 1 + 2 * (ManagersList::MAX_MANAGERS + 1) + 1 + Self::MAX_BINDINGS;
    /// The longest entry.
    pub const MAX_ENTRY_BYTES: usize = 1 + max(
        MAX_ACL_BYTES,
        max(
            MAX_HANDOVER_BYTES,
            max(
                max(MAX_MANAGERS_BYTES, MemberBinding::BYTES),
                CarriedHomes::MAX_BYTES,
            ),
        ),
    );
    /// The most bytes all entries take together (about 1.2 MB).
    pub const MAX_ENTRIES_BYTES: usize = (Self::MAX_HANDOVERS + 1) * (1 + MAX_HANDOVER_BYTES)
        + (1 + MAX_MANAGERS_BYTES)
        + (ManagersList::MAX_MANAGERS + 1) * (1 + MAX_ACL_BYTES + 1 + HomeList::MAX_BYTES)
        + (1 + CarriedHomes::MAX_BYTES)
        + Self::MAX_BINDINGS * (1 + MemberBinding::BYTES);

    /// Nothing yet for map `map_id`, founded by `founding_owner`.
    pub fn new(map_id: MapId, founding_owner: SigningPublicKey) -> Self {
        Self {
            map_id,
            roles: MapRoles::new(founding_owner),
            bindings: BTreeMap::new(),
        }
    }

    /// Reads entries as [`to_entries`](Self::to_entries) wrote them, as
    /// one merge. Entries that don't read, or are for another map, are
    /// skipped.
    pub fn from_entries<'a>(
        map_id: MapId,
        founding_owner: SigningPublicKey,
        entries: impl IntoIterator<Item = &'a [u8]>,
    ) -> Self {
        let mut out = Self::new(map_id, founding_owner);
        for entry in entries {
            if let Ok(snapshot) = Snapshot::from_bytes(entry) {
                out.put(snapshot);
            }
        }
        out.prune();
        out
    }

    pub fn map_id(&self) -> MapId {
        self.map_id
    }

    /// The owner, managers, ACL and homes these resolve to.
    pub fn roles(&self) -> &MapRoles {
        &self.roles
    }

    /// Every binding kept, by key.
    pub fn bindings(&self) -> impl Iterator<Item = &MemberBinding> {
        self.bindings.values()
    }

    /// The onion service key `member` claims, if its binding is kept.
    pub fn address_of(&self, member: SigningPublicKey) -> Option<[u8; 32]> {
        self.bindings.get(&member).map(MemberBinding::onion_key)
    }

    /// The keys whose bindings claim the onion service `onion_key`, by key.
    /// Usually one; more if a member claimed another's address.
    pub fn members_at(&self, onion_key: [u8; 32]) -> Vec<SigningPublicKey> {
        self.bindings
            .values()
            .filter(|b| b.onion_key == onion_key)
            .map(|b| b.signer)
            .collect()
    }

    /// Puts in one snapshot. Returns whether what is kept changed.
    pub fn insert(&mut self, snapshot: Snapshot) -> bool {
        let before = self.clone();
        self.put(snapshot);
        self.prune();
        *self != before
    }

    /// Puts in everything `other` holds. Returns whether what is kept
    /// changed.
    pub fn merge(&mut self, other: &RoleSnapshots) -> Result<bool, DifferentMap> {
        if other.map_id != self.map_id || other.roles.founding_owner != self.roles.founding_owner {
            return Err(DifferentMap);
        }
        let before = self.clone();
        let _ = self.roles.merge(&other.roles);
        for binding in other.bindings.values() {
            self.put(Snapshot::Binding(binding.clone()));
        }
        self.prune();
        Ok(*self != before)
    }

    /// Everything kept, each as [`Snapshot::to_bytes`], to send or store.
    pub fn to_entries(&self) -> Vec<Vec<u8>> {
        let roles = &self.roles;
        roles
            .handovers()
            .map(|s| Snapshot::Handover(s.clone()).to_bytes())
            .chain(
                roles
                    .managers_lists()
                    .map(|s| Snapshot::Managers(s.clone()).to_bytes()),
            )
            .chain(roles.acls().map(|s| Snapshot::Acl(s.clone()).to_bytes()))
            .chain(
                self.bindings
                    .values()
                    .map(|s| Snapshot::Binding(s.clone()).to_bytes()),
            )
            .chain((roles.homes.values()).map(|s| Snapshot::Homes(s.clone()).to_bytes()))
            .chain(
                (roles.carried_homes.values())
                    .map(|s| Snapshot::CarriedHomes(s.clone()).to_bytes()),
            )
            .collect()
    }

    /// Puts a snapshot in without pruning.
    fn put(&mut self, snapshot: Snapshot) {
        match snapshot {
            Snapshot::Handover(s) => {
                self.roles.insert_handover(s);
            }
            Snapshot::Managers(s) => {
                self.roles.insert_managers(s);
            }
            Snapshot::Acl(s) => {
                self.roles.insert_acl(s);
            }
            Snapshot::Binding(s) if s.map_id == self.map_id => {
                if self
                    .bindings
                    .get(&s.signer)
                    .is_none_or(|held| s.to_bytes() > held.to_bytes())
                {
                    self.bindings.insert(s.signer, s);
                }
            }
            Snapshot::Binding(_) => {}
            Snapshot::Homes(s) => {
                self.roles.insert_homes(s);
            }
            Snapshot::CarriedHomes(s) => {
                self.roles.insert_carried_homes(s);
            }
        }
    }

    /// Drops what doesn't count (see the type's docs).
    fn prune(&mut self) {
        self.roles.prune();
        let roles = &self.roles;
        let counts = |key: &SigningPublicKey| roles.may_sign_acl(*key);
        if self.bindings.len() > Self::MAX_BINDINGS {
            let mut keys: Vec<SigningPublicKey> = self.bindings.keys().copied().collect();
            // Role holders first (`false` sorts first), then by key.
            keys.sort_by_cached_key(|key| (!counts(key), *key));
            for key in &keys[Self::MAX_BINDINGS..] {
                self.bindings.remove(key);
            }
        }
    }
}
