//! The way to other computers: iroh, from one to the other and encrypted, on threads of its own. Whoever shares a
//! drawing waits for guests, and guests come with an invitation. All messages between guests go through the one
//! who shares.
//!
//! Nothing here knows what is in a message about the drawing. `session` tells what to send and gets what came.
//!
//! On one stream in each direction, each message begins with its length as u32 and its kind. Images have streams
//! of their own, so that nothing waits for them. Where somebody points goes in single packets that may be lost.
//! What somebody says out loud as well, and the pictures of faces. They never wait for the window, see `Air`.

use crate::kept::ShareId;
use crate::merge::{Name, Reader, list, put};
use anyhow::{Context as _, bail, ensure};
use iroh::endpoint::{
    Connection, ConnectionError, QuicTransportConfig, RecvStream, SendStream, VarInt, presets,
};
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey, TransportAddr};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::{sleep, timeout};

/// Android tells the servers of names only to whoever has the app's context. To be called once, before anything else
/// here.
///
/// # Safety
/// Both pointers, to the virtual machine and to the context, have to be valid until the process ends.
#[cfg(target_os = "android")]
pub unsafe fn use_context(vm: *mut std::ffi::c_void, context: *mut std::ffi::c_void) {
    // SAFETY: as above.
    unsafe { iroh::dns::install_android_jni_context(vm, context) }
}

const ALPN: &[u8] = b"denkink/1";
/// A message is not longer than this, and an image neither.
const LARGEST: usize = 64 << 20;
/// So much of what came waits for the board at most, in KiB. Then whoever sends has to wait.
const WAITS: usize = 96 << 10;
/// Whoever does not take what is sent to them for so many bytes has to come again.
const SLOW: usize = 512 << 20;
/// So long is a question open whether somebody may come in.
const PATIENCE: Duration = Duration::from_secs(600);
/// So long until a computer that says nothing any more counts as gone.
const SILENCE: Duration = Duration::from_secs(12);
/// So many bytes of single packets can wait for a line, and with so many of them faces are left out.
const ROOM: usize = 1 << 20;
const FULL: usize = 16 << 10;

/// What a message is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// The first message of a guest, and the answer to it.
    Hello = 1,
    Welcome = 2,
    /// Changes of the drawing, see `merge`.
    Parcel = 3,
    /// Who is there.
    Seats = 4,
    /// The names of images that somebody needs.
    Want = 5,
    /// The table with its agents, or nothing if the sender has none.
    Table = 6,
    /// What was said to agents.
    Said = 7,
    /// Somebody wants to have the table, or the answer to that.
    Over = 8,
    /// Letters of a text that several write, see `script`.
    Letters = 9,
    /// Somebody who thinks along for all, see `session::thinking`. Only for those who say that they know it.
    Mind = 10,
}

impl Kind {
    fn of(n: u8) -> anyhow::Result<Self> {
        let all = [
            Self::Hello,
            Self::Welcome,
            Self::Parcel,
            Self::Seats,
            Self::Want,
            Self::Table,
            Self::Said,
            Self::Over,
            Self::Letters,
            Self::Mind,
        ];
        let kind = all.into_iter().find(|k| *k as u8 == n);
        kind.context("a message of an unknown kind")
    }
}

/// Why somebody is not connected any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Nobody meant it. One can try again.
    Lost,
    /// The one who shares has stopped it, or the guest has left.
    Over,
    /// Not let in, or sent away.
    Refused,
    /// The invitation does not count, or not any more.
    Invalid,
    /// The other one has a version of the app that speaks differently.
    Version,
    /// They have closed the drawing, and it goes on when they open it again.
    Paused,
}

impl End {
    const ALL: [(Self, u32); 5] = [
        (Self::Over, 1),
        (Self::Refused, 2),
        (Self::Invalid, 3),
        (Self::Version, 4),
        (Self::Paused, 5),
    ];

    fn code(self) -> VarInt {
        let known = Self::ALL.iter().find(|a| a.0 == self);
        VarInt::from_u32(known.map_or(0, |a| a.1))
    }

    fn of(e: &ConnectionError) -> Self {
        match e {
            ConnectionError::ApplicationClosed(c) => {
                let known = Self::ALL
                    .iter()
                    .find(|a| VarInt::from_u32(a.1) == c.error_code);
                known.map_or(Self::Lost, |a| a.0)
            }
            _ => Self::Lost,
        }
    }
}

/// Whoever has it can ask to come in. It is worth nothing once the sharing has ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Invitation {
    to: EndpointAddr,
    secret: [u8; 16],
    /// Which drawing it is, for whoever has a copy already. Older versions do not say it.
    pub share: Option<ShareId>,
}

pub const SCHEME: &str = "denkink://join/";

impl Invitation {
    /// The key of whoever shares, on this line.
    pub fn host(&self) -> [u8; 32] {
        *self.to.id.as_bytes()
    }

    pub fn text(&self) -> String {
        let mut b = vec![1];
        b.extend(self.to.id.as_bytes());
        b.extend(self.secret);
        let relays: Vec<String> = self.to.relay_urls().map(ToString::to_string).collect();
        put(&mut b, relays.len() as u64);
        relays.iter().for_each(|r| list(&mut b, r.as_bytes()));
        for a in self.to.ip_addrs() {
            list(&mut b, a.to_string().as_bytes());
        }
        let mut text = format!("{SCHEME}{}", data_encoding::BASE64URL_NOPAD.encode(&b));
        if let Some(id) = &self.share {
            // Older versions stop reading at the point.
            text += &format!(".{}", data_encoding::HEXLOWER.encode(id));
        }
        text
    }

    /// None: this is something else. There may be words around it.
    pub fn find(text: &str) -> Option<anyhow::Result<Self>> {
        let (_, rest) = text.split_once(SCHEME)?;
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        let (link, more) = rest.split_at(end.unwrap_or(rest.len()));
        let share = more.strip_prefix('.').and_then(|m| m.get(..32));
        let share = share.and_then(|m| data_encoding::HEXLOWER.decode(m.as_bytes()).ok());
        let share = share.and_then(|b| b.try_into().ok());
        Some(Self::parse(link).map(|i| Self { share, ..i }))
    }

    fn parse(text: &str) -> anyhow::Result<Self> {
        ensure!(text.len() < 2000, "this invitation is too long");
        let b = data_encoding::BASE64URL_NOPAD.decode(text.as_bytes());
        let b = b.context("a part of the invitation is missing")?;
        let mut r = Reader(&b);
        ensure!(
            r.array()? == [1],
            "this invitation is for another version of Denkink"
        );
        let id = EndpointId::from_bytes(&r.array()?).context("the invitation is damaged")?;
        let secret = r.array()?;
        let mut to = EndpointAddr::new(id);
        for _ in 0..r.whole()?.min(4) {
            let url = std::str::from_utf8(r.list()?)?.parse()?;
            to = to.with_relay_url(url);
        }
        while !r.0.is_empty() {
            let addr: SocketAddr = std::str::from_utf8(r.list()?)?.parse()?;
            to = to.with_ip_addr(addr);
        }
        Ok(Self {
            to,
            secret,
            share: None,
        })
    }
}

/// What a guest says first. The rest is for `session`.
pub struct Hello(pub Vec<u8>);

/// A guest, while the connection lasts. If they come again they get another number.
pub type Guest = u64;

/// It counts as waiting until it is dropped.
pub struct Held(#[allow(dead_code)] Option<OwnedSemaphorePermit>);

/// What is said out loud, a fiftieth of a second of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    /// The number of whoever says it.
    pub from: u64,
    /// Which piece it is, counted by whoever says it.
    pub at: u32,
    pub speech: Vec<u8>,
}

impl Sound {
    /// Points begin with the number of who points. Nobody has this one, so versions that hear nothing yet take it
    /// for nobody.
    const MARK: [u8; 8] = [0; 8];
    /// Speech never needs that much.
    const LARGEST: usize = 600;

    fn encode(&self) -> Vec<u8> {
        let mut b = Self::MARK.to_vec();
        b.extend(self.from.to_le_bytes());
        b.extend(self.at.to_le_bytes());
        b.extend(&self.speech);
        b
    }

    /// None: it is about something else.
    fn decode(b: &[u8]) -> Option<Self> {
        let b = b.strip_prefix(&Self::MARK)?;
        let (from, b) = b.split_first_chunk()?;
        let (at, speech) = b.split_first_chunk()?;
        (speech.len() <= Self::LARGEST).then(|| Self {
            from: u64::from_le_bytes(*from),
            at: u32::from_le_bytes(*at),
            speech: speech.to_vec(),
        })
    }
}

/// A part of a picture of somebody's face.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub from: u64,
    /// Which picture it belongs to, counted by whoever is on it.
    pub at: u32,
    /// The picture can be read without the ones before.
    pub whole: bool,
    /// Which part of how many.
    pub part: u8,
    pub of: u8,
    pub data: Vec<u8>,
}

/// What is said about faces.
#[derive(Clone, Debug, PartialEq)]
pub enum Sight {
    Piece(Piece),
    /// Somebody has missed a picture of the one with this number and needs a whole one.
    Want(u64),
}

impl Piece {
    /// So many bytes fit into a packet on every way.
    pub const MOST: usize = 1000;
}

impl Sight {
    /// These are nobody's numbers either, see `Sound::MARK`.
    const PIECE: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 1];
    const WANT: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 2];

    fn encode(&self) -> Vec<u8> {
        match self {
            Self::Piece(p) => {
                let mut b = Self::PIECE.to_vec();
                b.extend(p.from.to_le_bytes());
                b.extend(p.at.to_le_bytes());
                b.extend([u8::from(p.whole), p.part, p.of]);
                b.extend(&p.data);
                b
            }
            Self::Want(who) => [Self::WANT, who.to_le_bytes()].concat(),
        }
    }

    /// None: it is about something else.
    fn decode(b: &[u8]) -> Option<Self> {
        if let Some(b) = b.strip_prefix(&Self::WANT) {
            return Some(Self::Want(u64::from_le_bytes(b.try_into().ok()?)));
        }
        let b = b.strip_prefix(&Self::PIECE)?;
        let (from, b) = b.split_first_chunk()?;
        let (at, b) = b.split_first_chunk()?;
        let ([whole, part, of], data) = b.split_first_chunk()?;
        (data.len() <= Piece::MOST && part < of).then(|| {
            Self::Piece(Piece {
                from: u64::from_le_bytes(*from),
                at: u32::from_le_bytes(*at),
                whole: *whole == 1,
                part: *part,
                of: *of,
                data: data.to_vec(),
            })
        })
    }
}

type Ear = Box<dyn Fn(Sound) + Send>;
type Eye = Box<dyn Fn(Sight) + Send>;

/// Who hears each other. It is asked on every packet, so it does not go through the window, which may be covered.
#[derive(Default)]
struct Floor {
    /// For the host the guests that are in, with their numbers. For a guest only the host.
    who: Vec<(Guest, u64)>,
    ear: Option<Ear>,
    eye: Option<Eye>,
}

/// The way for what is said out loud, and for faces.
#[derive(Clone)]
pub struct Air(Arc<Net>);

impl Air {
    /// To all others. It may get lost.
    pub fn say(&self, s: &Sound) {
        let floor = self.0.floor.lock().expect("the floor");
        self.0.send_sound(&floor, None, s);
    }

    /// `ear` hears what others say from now on.
    pub fn listen(&self, ear: impl Fn(Sound) + Send + 'static) {
        self.0.floor.lock().expect("the floor").ear = Some(Box::new(ear));
    }

    /// All parts of a picture, to all others. They may get lost.
    pub fn show(&self, all: &[Piece]) {
        let floor = self.0.floor.lock().expect("the floor");
        for (i, p) in all.iter().enumerate() {
            self.0.send_piece(&floor, None, p, i == 0);
        }
    }

    /// Asks somebody for a whole picture. It may get lost.
    pub fn want(&self, who: u64) {
        let floor = self.0.floor.lock().expect("the floor");
        self.0.send_want(&floor, who);
    }

    /// `eye` gets what comes about faces from now on.
    pub fn watch(&self, eye: impl Fn(Sight) + Send + 'static) {
        self.0.floor.lock().expect("the floor").eye = Some(Box::new(eye));
    }
}

/// What came from the network.
pub enum News {
    /// Others can come from here on.
    Open(Invitation),
    /// Somebody has a valid invitation and says who they are. `key` stays the same if they come again.
    Asks {
        guest: Guest,
        key: [u8; 32],
        hello: Vec<u8>,
    },
    /// As a guest: they are there, and have heard who wants to come in.
    Reached,
    /// As a guest: they have let me in.
    Welcome(Guest, Vec<u8>),
    Message(Guest, Kind, Vec<u8>, Held),
    Point(Guest, Vec<u8>),
    Image(Guest, Name, Vec<u8>, Held),
    Left(Guest, End),
    /// It cannot begin at all.
    Failed(String),
}

type Bytes = Arc<Vec<u8>>;

/// Makes messages where nobody waits for it.
type Make = Box<dyn FnOnce() -> Vec<Vec<u8>> + Send>;

enum Out {
    Message(Kind, Bytes),
    Many(Kind, Make),
    Image(Name, Bytes),
    Close(End),
}

enum Order {
    Send(Guest, Out),
    Point(Vec<Guest>, Vec<u8>),
    /// As a guest: goes there with this, after a pause.
    Join(Invitation, Vec<u8>, Duration),
    End(End),
}

struct Peer {
    connection: Connection,
    out: UnboundedSender<Out>,
    waits: Arc<AtomicUsize>,
}

/// What the threads share.
struct Net {
    news: Mutex<Vec<News>>,
    wake: Box<dyn Fn() + Send + Sync>,
    room: Arc<Semaphore>,
    peers: Mutex<HashMap<Guest, Peer>>,
    next: AtomicUsize,
    is_host: bool,
    floor: Mutex<Floor>,
}

impl Net {
    fn tell(&self, n: News) {
        self.news.lock().expect("news").push(n);
        (self.wake)();
    }

    /// To everybody on the floor but one.
    fn send_sound(&self, floor: &Floor, but: Option<Guest>, s: &Sound) {
        let b = bytes::Bytes::from(s.encode());
        let peers = self.peers.lock().expect("peers");
        let to = floor.who.iter().filter(|w| Some(w.0) != but);
        for p in to.filter_map(|w| peers.get(&w.0)) {
            let _ = p.connection.send_datagram(b.clone());
        }
    }

    /// To everybody on the floor but one. Speech never waits for faces: where too much waits already, nothing of
    /// them is sent, and whoever misses it asks.
    fn send_piece(&self, floor: &Floor, but: Option<Guest>, p: &Piece, first: bool) {
        let b = bytes::Bytes::from(Sight::Piece(p.clone()).encode());
        let peers = self.peers.lock().expect("peers");
        let to = floor.who.iter().filter(|w| Some(w.0) != but);
        for q in to.filter_map(|w| peers.get(&w.0)) {
            let waits = ROOM.saturating_sub(q.connection.datagram_send_buffer_space());
            // What has begun may go on a little longer.
            if waits < if first { FULL } else { 3 * FULL } {
                let _ = q.connection.send_datagram(b.clone());
            }
        }
    }

    /// To the one it is about, or to the host, who knows the way.
    fn send_want(&self, floor: &Floor, who: u64) {
        let b = bytes::Bytes::from(Sight::Want(who).encode());
        let peers = self.peers.lock().expect("peers");
        let to = floor.who.iter().filter(|w| !self.is_host || w.1 == who);
        for q in to.filter_map(|w| peers.get(&w.0)) {
            let _ = q.connection.send_datagram(b.clone());
        }
    }

    /// Something about faces has come. The host passes it on.
    fn see(&self, guest: Guest, mut s: Sight) {
        let floor = self.floor.lock().expect("the floor");
        let Some((_, number)) = floor.who.iter().find(|w| w.0 == guest) else {
            return;
        };
        if self.is_host {
            match &mut s {
                Sight::Piece(p) => {
                    // Nobody shows somebody else.
                    p.from = *number;
                    self.send_piece(&floor, Some(guest), p, p.part == 0);
                }
                Sight::Want(who) => self.send_want(&floor, *who),
            }
        }
        if let Some(eye) = &floor.eye {
            eye(s);
        }
    }

    /// Somebody says something. The host passes it on.
    fn hear(&self, guest: Guest, mut s: Sound) {
        let floor = self.floor.lock().expect("the floor");
        let Some((_, number)) = floor.who.iter().find(|w| w.0 == guest) else {
            return;
        };
        if self.is_host {
            // Nobody speaks for somebody else.
            s.from = *number;
            self.send_sound(&floor, Some(guest), &s);
        }
        if let Some(ear) = &floor.ear {
            ear(s);
        }
    }

    /// Waits as long as too much of what came before is not done yet.
    async fn hold(&self, bytes: usize) -> Held {
        let some = (bytes >> 10).clamp(1, WAITS) as u32;
        Held(self.room.clone().acquire_many_owned(some).await.ok())
    }
}

/// Where computers meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reach {
    /// Anywhere. Helpers of iroh tell where a computer is, and pass on what is encrypted where no direct way is
    /// found.
    World,
    /// Only on this computer, for tests.
    #[cfg_attr(not(test), allow(dead_code))]
    Here,
}

/// It ends when this is dropped.
pub struct Link {
    /// The key of this end. It is a new one each time.
    pub id: [u8; 32],
    end: End,
    orders: UnboundedSender<Order>,
    net: Arc<Net>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Link {
    /// Waits for guests. `wake` is called whenever there is news.
    pub fn host(reach: Reach, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self::new(reach, None::<(_, fn(&[u8; 32]) -> Hello)>, wake)
    }

    /// Goes to somebody who shares a drawing.
    pub fn join(
        reach: Reach,
        to: Invitation,
        hello: impl FnOnce(&[u8; 32]) -> Hello,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self::new(reach, Some((to, hello)), wake)
    }

    fn new(
        reach: Reach,
        to: Option<(Invitation, impl FnOnce(&[u8; 32]) -> Hello)>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let (orders, inbox) = unbounded_channel();
        let net = Arc::new(Net {
            news: Mutex::default(),
            wake: Box::new(wake),
            room: Arc::new(Semaphore::new(WAITS)),
            peers: Mutex::default(),
            next: AtomicUsize::new(1),
            is_host: to.is_none(),
            floor: Mutex::default(),
        });
        let own = net.clone();
        let is_host = to.is_none();
        let key = SecretKey::generate();
        let id = *key.public().as_bytes();
        if let Some((to, hello)) = to {
            let _ = orders.send(Order::Join(to, hello(&id).0, Duration::ZERO));
        }
        let run = move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("link")
                .enable_all()
                .build();
            let done = runtime.map_err(anyhow::Error::from).and_then(|r| {
                let done = r.block_on(run(own.clone(), reach, is_host, key, inbox));
                r.shutdown_timeout(Duration::from_millis(200));
                done
            });
            if let Err(e) = done {
                own.tell(News::Failed(format!("{e:#}")));
            }
        };
        let thread = std::thread::Builder::new().name("link".into()).spawn(run);
        Self {
            id,
            end: End::Over,
            orders,
            net,
            thread: thread.ok(),
        }
    }

    pub fn news(&self) -> Vec<News> {
        std::mem::take(&mut *self.net.news.lock().expect("news"))
    }

    pub fn has_news(&self) -> bool {
        !self.net.news.lock().expect("news").is_empty()
    }

    fn order(&self, o: Order) {
        // If the threads are gone, that was told already.
        let _ = self.orders.send(o);
    }

    pub fn send(&self, to: &[Guest], kind: Kind, b: Vec<u8>) {
        let b = Arc::new(b);
        for &g in to {
            self.order(Order::Send(g, Out::Message(kind, b.clone())));
        }
    }

    /// What takes a while to write down. All that is sent afterwards comes after it.
    pub fn send_made(
        &self,
        to: Guest,
        kind: Kind,
        make: impl FnOnce() -> Vec<Vec<u8>> + Send + 'static,
    ) {
        self.order(Order::Send(to, Out::Many(kind, Box::new(make))));
    }

    pub fn send_image(&self, to: Guest, name: Name, file: Vec<u8>) {
        self.order(Order::Send(to, Out::Image(name, Arc::new(file))));
    }

    /// Only these hear what is said out loud, and are heard.
    pub fn set_floor(&self, who: Vec<(Guest, u64)>) {
        self.net.floor.lock().expect("the floor").who = who;
    }

    pub fn air(&self) -> Air {
        Air(self.net.clone())
    }

    /// It may get lost.
    pub fn point(&self, to: Vec<Guest>, b: Vec<u8>) {
        self.order(Order::Point(to, b));
    }

    /// Why it ends when this is dropped.
    pub fn end_with(&mut self, why: End) {
        self.end = why;
    }

    pub fn close(&self, guest: Guest, why: End) {
        self.order(Order::Send(guest, Out::Close(why)));
    }

    /// As if somebody had pulled the plug.
    #[cfg(any(test, feature = "trial"))]
    pub fn cut(&self) {
        for p in self.net.peers.lock().expect("peers").values() {
            p.connection.close(End::Lost.code(), b"");
        }
    }

    /// As a guest, once more.
    pub fn again(&self, to: Invitation, hello: Hello, pause: Duration) {
        self.order(Order::Join(to, hello.0, pause));
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // The others hear that it was meant. The window does not wait long for that.
        self.order(Order::End(self.end));
        let Some(t) = self.thread.take() else { return };
        for _ in 0..60 {
            if t.is_finished() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

async fn run(
    net: Arc<Net>,
    reach: Reach,
    is_host: bool,
    key: SecretKey,
    mut orders: UnboundedReceiver<Order>,
) -> anyhow::Result<()> {
    let config = QuicTransportConfig::builder()
        .max_idle_timeout(Some(SILENCE.try_into()?))
        .datagram_send_buffer_size(ROOM)
        .max_concurrent_uni_streams(8u32.into())
        .max_concurrent_bidi_streams(1u32.into())
        .build();
    let builder = match reach {
        Reach::World => Endpoint::builder(presets::N0),
        Reach::Here => Endpoint::builder(presets::Minimal)
            .relay_mode(iroh::RelayMode::Disabled)
            .clear_ip_transports()
            .bind_addr((IpAddr::from([127, 0, 0, 1]), 0))?,
    };
    let builder = builder.secret_key(key).transport_config(config);
    let alpns = if is_host {
        vec![ALPN.to_vec()]
    } else {
        Vec::new()
    };
    let endpoint = builder.alpns(alpns).bind().await?;
    let mut secret = [0; 16];
    secret.copy_from_slice(&SecretKey::generate().to_bytes()[..16]);
    if is_host {
        tokio::spawn(open(net.clone(), endpoint.clone(), reach, secret));
        tokio::spawn(accept(net.clone(), endpoint.clone(), secret));
    }
    let mut end = End::Over;
    while let Some(o) = orders.recv().await {
        match o {
            Order::Send(to, out) => {
                if let Some(p) = net.peers.lock().expect("peers").get(&to) {
                    p.push(out);
                }
            }
            Order::Point(to, b) => {
                let b = bytes::Bytes::from(b);
                let peers = net.peers.lock().expect("peers");
                for p in to.iter().filter_map(|g| peers.get(g)) {
                    let _ = p.connection.send_datagram(b.clone());
                }
            }
            Order::Join(to, hello, pause) => {
                tokio::spawn(join(net.clone(), endpoint.clone(), to, hello, pause));
            }
            Order::End(why) => {
                end = why;
                break;
            }
        }
    }
    for (_, p) in net.peers.lock().expect("peers").drain() {
        p.connection.close(end.code(), b"");
    }
    // Until the others have heard it.
    let _ = timeout(Duration::from_millis(500), endpoint.close()).await;
    Ok(())
}

impl Net {
    /// From here on `guest` gets messages. They end with it.
    fn enter(self: &Arc<Self>, guest: Guest, c: &Connection, send: SendStream) {
        let (out, rest) = unbounded_channel();
        let waits = Arc::new(AtomicUsize::new(0));
        let peer = Peer {
            connection: c.clone(),
            out,
            waits: waits.clone(),
        };
        self.peers.lock().expect("peers").insert(guest, peer);
        tokio::spawn(write(c.clone(), send, rest, waits));
    }
}

impl Peer {
    fn push(&self, out: Out) {
        let n = match &out {
            Out::Message(_, b) | Out::Image(_, b) => b.len(),
            _ => 0,
        };
        if self.waits.fetch_add(n, Ordering::Relaxed) > SLOW {
            // They come again and get what they have not seen.
            self.connection.close(End::Lost.code(), b"");
        }
        let _ = self.out.send(out);
    }
}

/// The invitation is there once somebody could come with it.
async fn open(net: Arc<Net>, endpoint: Endpoint, reach: Reach, secret: [u8; 16]) {
    let online = reach == Reach::World
        && timeout(Duration::from_secs(8), endpoint.online())
            .await
            .is_ok();
    let all = endpoint.addr();
    let mut to = EndpointAddr::new(all.id);
    // Through a helper one is found from anywhere, and then a direct way is looked for. Without one, only
    // computers near this one can come, and they need its address.
    for a in all.addrs {
        let is_relay = matches!(a, TransportAddr::Relay(_));
        if is_relay == online {
            to = to.with_addrs([a]);
        }
    }
    net.tell(News::Open(Invitation {
        to,
        secret,
        share: None,
    }));
}

async fn accept(net: Arc<Net>, endpoint: Endpoint, secret: [u8; 16]) {
    while let Some(incoming) = endpoint.accept().await {
        let net = net.clone();
        tokio::spawn(async move {
            let Ok(c) = incoming.await else { return };
            if let Err(e) = guest_comes(&net, &c, secret).await {
                eprintln!("a guest: {e:#}");
                c.close(End::Invalid.code(), b"");
            }
        });
    }
}

async fn guest_comes(net: &Arc<Net>, c: &Connection, secret: [u8; 16]) -> anyhow::Result<()> {
    let first = async {
        let (send, mut recv) = c.accept_bi().await?;
        let mut key = [0; 16];
        recv.read_exact(&mut key).await?;
        // Takes the same time wherever they differ.
        let differ = key.iter().zip(&secret).fold(0, |d, (a, b)| d | (a ^ b));
        ensure!(
            differ == 0,
            "somebody came with an invitation that does not count"
        );
        let (kind, hello) = message(&mut recv, 1 << 20).await?.context("no greeting")?;
        ensure!(kind == Kind::Hello, "no greeting");
        anyhow::Ok((send, recv, hello))
    };
    let (send, recv, hello) = timeout(Duration::from_secs(10), first).await??;
    let guest = net.next.fetch_add(1, Ordering::Relaxed) as Guest;
    net.enter(guest, c, send);
    net.tell(News::Asks {
        guest,
        key: *c.remote_id().as_bytes(),
        hello,
    });
    listen(net, guest, c, recv).await;
    Ok(())
}

async fn join(net: Arc<Net>, endpoint: Endpoint, to: Invitation, hello: Vec<u8>, pause: Duration) {
    sleep(pause).await;
    let guest = net.next.fetch_add(1, Ordering::Relaxed) as Guest;
    let first = async {
        let c = endpoint.connect(to.to, ALPN).await?;
        let (mut send, recv) = c.open_bi().await?;
        send.write_all(&to.secret).await?;
        write_message(&mut send, Kind::Hello, &hello).await?;
        anyhow::Ok((c, send, recv))
    };
    let (c, send, mut recv) = match timeout(Duration::from_secs(20), first).await {
        Ok(Ok(all)) => all,
        Ok(Err(e)) => {
            eprintln!("no connection: {e:#}");
            net.tell(News::Left(guest, End::Lost));
            return;
        }
        Err(_) => {
            net.tell(News::Left(guest, End::Lost));
            return;
        }
    };
    net.enter(guest, &c, send);
    net.tell(News::Reached);
    // Somebody has to say yes first.
    match timeout(PATIENCE, message(&mut recv, LARGEST)).await {
        Ok(Ok(Some((Kind::Welcome, b)))) => net.tell(News::Welcome(guest, b)),
        Err(_) => c.close(End::Over.code(), b""),
        _ => {}
    }
    listen(&net, guest, &c, recv).await;
}

/// Everything that comes from one, until they are gone.
async fn listen(net: &Arc<Net>, guest: Guest, c: &Connection, mut recv: RecvStream) {
    let messages = async {
        while let Some((kind, b)) = message(&mut recv, LARGEST).await? {
            let held = net.hold(b.len()).await;
            net.tell(News::Message(guest, kind, b, held));
        }
        // The other one never ends it before the connection.
        c.closed().await;
        anyhow::Ok(())
    };
    let images = async {
        loop {
            let mut s = c.accept_uni().await?;
            let mut name = [0; 32];
            s.read_exact(&mut name).await?;
            let b = s.read_to_end(LARGEST).await?;
            let held = net.hold(b.len()).await;
            net.tell(News::Image(guest, name, b, held));
        }
        #[allow(unreachable_code)]
        anyhow::Ok(())
    };
    let points = async {
        loop {
            let b = c.read_datagram().await?;
            if let Some(s) = Sound::decode(&b) {
                net.hear(guest, s);
                continue;
            }
            if let Some(s) = Sight::decode(&b) {
                net.see(guest, s);
                continue;
            }
            // The next one says where they are by then.
            if net.room.available_permits() > 0 {
                net.tell(News::Point(guest, b.to_vec()));
            }
        }
        #[allow(unreachable_code)]
        anyhow::Ok(())
    };
    let done = tokio::select! {
        d = messages => d,
        d = images => d,
        d = points => d,
    };
    if c.close_reason().is_none() {
        if let Err(e) = done {
            eprintln!("what somebody said cannot be read: {e:#}");
        }
        c.close(End::Lost.code(), b"");
    }
    let why = c.close_reason().map_or(End::Lost, |e| End::of(&e));
    net.peers.lock().expect("peers").remove(&guest);
    net.tell(News::Left(guest, why));
}

/// None: there are no more.
async fn message(r: &mut RecvStream, most: usize) -> anyhow::Result<Option<(Kind, Vec<u8>)>> {
    let mut head = [0; 5];
    let mut n = 0;
    while n < head.len() {
        match r.read(&mut head[n..]).await? {
            Some(k) => n += k,
            None if n == 0 => return Ok(None),
            None => bail!("a message ends early"),
        }
    }
    let [a, b, c, d, kind] = head;
    let long = u32::from_le_bytes([a, b, c, d]) as usize;
    let kind = Kind::of(kind)?;
    ensure!(long <= most, "a message is too long");
    // Memory for what really comes, not for what is promised.
    let mut out = Vec::with_capacity(long.min(1 << 20));
    while out.len() < long {
        let chunk = r.read_chunk(long - out.len()).await?;
        out.extend_from_slice(&chunk.context("a message ends early")?);
    }
    Ok(Some((kind, out)))
}

async fn write_message(s: &mut SendStream, kind: Kind, b: &[u8]) -> anyhow::Result<()> {
    ensure!(b.len() <= LARGEST, "a message is too long");
    let [a, x, c, d] = (b.len() as u32).to_le_bytes();
    s.write_all(&[a, x, c, d, kind as u8]).await?;
    s.write_all(b).await?;
    Ok(())
}

/// Sends to one what is for them, in this sequence.
async fn write(
    c: Connection,
    mut s: SendStream,
    mut all: UnboundedReceiver<Out>,
    waits: Arc<AtomicUsize>,
) {
    let done = async {
        while let Some(o) = all.recv().await {
            match o {
                Out::Message(kind, b) => {
                    write_message(&mut s, kind, &b).await?;
                    waits.fetch_sub(b.len(), Ordering::Relaxed);
                }
                Out::Many(kind, make) => {
                    for b in tokio::task::spawn_blocking(make).await? {
                        write_message(&mut s, kind, &b).await?;
                    }
                }
                Out::Image(name, b) => {
                    let (c, waits) = (c.clone(), waits.clone());
                    tokio::spawn(async move {
                        let mut s = c.open_uni().await?;
                        // What is said about the drawing goes first.
                        let _ = s.set_priority(-1);
                        s.write_all(&name).await?;
                        s.write_all(&b).await?;
                        s.finish()?;
                        waits.fetch_sub(b.len(), Ordering::Relaxed);
                        anyhow::Ok(())
                    });
                }
                Out::Close(why) => {
                    c.close(why.code(), b"");
                    return Ok(());
                }
            }
        }
        // Nobody is there any more who could send something.
        c.closed().await;
        anyhow::Ok(())
    };
    // If it breaks, whoever listens notices it as well.
    let _: anyhow::Result<()> = done.await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invitation_survives_being_sent() {
        let id = SecretKey::generate().public();
        let to = EndpointAddr::new(id)
            .with_relay_url("https://relay.example.org./".parse().unwrap())
            .with_ip_addr("192.168.1.7:4711".parse().unwrap());
        let i = Invitation {
            to,
            secret: [7; 16],
            share: None,
        };
        let known = Invitation {
            share: Some([0xab; 16]),
            ..i.clone()
        };
        assert_eq!(Invitation::find(&known.text()).unwrap().unwrap(), known);
        let mail = format!("Here: {}.", known.text());
        assert_eq!(Invitation::find(&mail).unwrap().unwrap(), known);
        let text = i.text();
        assert_eq!(Invitation::find(&text).unwrap().unwrap(), i);
        let mail = format!("Hi!\nCome here: {text}.\nSee you");
        assert_eq!(Invitation::find(&mail).unwrap().unwrap(), i);
        assert!(Invitation::find("https://example.org/join").is_none());
        assert!(Invitation::find(&text[..60]).unwrap().is_err());
    }

    #[test]
    fn faces_have_their_own_packets() {
        let piece = Piece {
            from: 77,
            at: 9,
            whole: true,
            part: 2,
            of: 3,
            data: vec![5; Piece::MOST],
        };
        for s in [Sight::Piece(piece), Sight::Want(12)] {
            let b = s.encode();
            // As much as every way takes.
            assert!(b.len() < 1100);
            assert_eq!(Sight::decode(&b).as_ref(), Some(&s));
            assert!(Sound::decode(&b).is_none());
            for n in 0..b.len().min(23) {
                assert_eq!(Sight::decode(&b[..n]), None);
            }
        }
    }
}
