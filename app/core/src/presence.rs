//! Which contacts have Denkink open, and invitations to them. Every device has one key that stays the same, and lines
//! to all contacts that are there, on threads of its own. Nothing of a drawing goes over them, see `link` for that.
//!
//! Whoever comes looks for all others once. So whoever is there already needs to look only seldom.
//!
//! On one stream each message begins with its length as u32 and its kind. Kinds that nobody knows are left out.

use crate::kept::ShareId;
use crate::link::Reach;
use crate::merge::{Reader, list, put};
use anyhow::ensure;
use iroh::endpoint::{Connection, QuicTransportConfig, RecvStream, SendStream, VarInt, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::timeout;

/// Who somebody is, on whatever line.
pub type Key = [u8; 32];

const ALPN: &[u8] = b"denkink-contacts/1";
const MOST: usize = 8 << 10;
/// So long until somebody who says nothing any more counts as gone.
const SILENCE: Duration = Duration::from_secs(20);
/// Between two times that one looks for somebody who is not there.
const FIRST: Duration = Duration::from_secs(3);
const LAST: Duration = Duration::from_secs(180);

const HELLO: u8 = 1;
const OFFER: u8 = 2;
const NO_OFFER: u8 = 3;
const DECLINED: u8 = 4;
/// Whether a drawing is still shared, and the answer if it is not.
const IS_IT: u8 = 5;
const IT_IS_NOT: u8 = 6;

/// Somebody shares a drawing and wants one to come.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    /// Each time somebody is asked it is another one.
    pub n: u64,
    /// As text, see `link::Invitation`.
    pub invitation: String,
    pub title: String,
    /// Nobody is called. It only says that a drawing is open that they share.
    pub quiet: bool,
}

impl Offer {
    fn encode(&self) -> Vec<u8> {
        let mut b = Vec::new();
        put(&mut b, self.n);
        list(&mut b, self.invitation.as_bytes());
        list(&mut b, self.title.as_bytes());
        b.push(u8::from(self.quiet));
        b
    }

    fn decode(b: &[u8]) -> anyhow::Result<Self> {
        let mut r = Reader(b);
        Ok(Self {
            n: r.whole()?,
            invitation: r.text(2000)?,
            title: r.text(120)?,
            quiet: r.array().is_ok_and(|b| b == [1]),
        })
    }
}

pub enum News {
    /// Somebody is there, with what they say of themselves.
    Here(Key, Vec<u8>),
    Gone(Key),
    /// None: not any more.
    Offer(Key, Option<Offer>),
    /// They do not come this time.
    Declined(Key, u64),
    /// They want to know whether this drawing is still shared.
    IsIt(Key, ShareId),
    ItIsNot(Key, ShareId),
    Failed(String),
}

struct Line {
    n: u64,
    connection: Connection,
    out: UnboundedSender<(u8, Vec<u8>)>,
}

/// What the threads share.
struct Net {
    news: Mutex<Vec<News>>,
    wake: Box<dyn Fn() + Send + Sync>,
    known: Mutex<HashSet<Key>>,
    /// Two who look for each other at the same time have two.
    lines: Mutex<HashMap<Key, Vec<Line>>>,
    hello: Mutex<Vec<u8>>,
    offers: Mutex<HashMap<Key, Offer>>,
    next: AtomicU64,
    /// Everybody is looked for at once.
    again: Notify,
}

enum Order {
    /// The contacts have changed.
    Known,
    End,
}

/// It ends when this is dropped.
pub struct Presence {
    orders: UnboundedSender<Order>,
    net: Arc<Net>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Presence {
    /// `hello`: what others hear of the one here.
    pub fn new(
        reach: Reach,
        key: SecretKey,
        hello: Vec<u8>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let (orders, inbox) = unbounded_channel();
        let net = Arc::new(Net {
            news: Mutex::default(),
            wake: Box::new(wake),
            known: Mutex::default(),
            lines: Mutex::default(),
            hello: Mutex::new(hello),
            offers: Mutex::default(),
            next: AtomicU64::new(1),
            again: Notify::new(),
        });
        let own = net.clone();
        let run = move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("presence")
                .enable_all()
                .build();
            let done = runtime.map_err(anyhow::Error::from).and_then(|r| {
                let done = r.block_on(run(own.clone(), reach, key, inbox));
                r.shutdown_timeout(Duration::from_millis(100));
                done
            });
            if let Err(e) = done {
                own.tell(News::Failed(format!("{e:#}")));
            }
        };
        let thread = std::thread::Builder::new()
            .name("presence".into())
            .spawn(run);
        Self {
            orders,
            net,
            thread: thread.ok(),
        }
    }

    pub fn news(&self) -> Vec<News> {
        std::mem::take(&mut *self.net.news.lock().expect("news"))
    }

    /// Only these see that one is there.
    pub fn know(&self, all: HashSet<Key>) {
        *self.net.known.lock().expect("known") = all;
        let _ = self.orders.send(Order::Known);
    }

    pub fn say_hello(&self, hello: Vec<u8>) {
        self.net.hello.lock().expect("hello").clone_from(&hello);
        let lines = self.net.lines.lock().expect("lines");
        for l in lines.values().flatten() {
            let _ = l.out.send((HELLO, hello.clone()));
        }
    }

    /// It waits if they are not there. None: it does not count any more.
    pub fn offer(&self, to: Key, what: Option<Offer>) {
        let message = match &what {
            Some(o) => (OFFER, o.encode()),
            None => (NO_OFFER, Vec::new()),
        };
        // In this sequence, so that a line that begins now has one or the other.
        let mut offers = self.net.offers.lock().expect("offers");
        match what {
            Some(o) => offers.insert(to, o),
            None => offers.remove(&to),
        };
        self.net.say(&to, &message);
    }

    /// Whether this drawing is still shared. Only a no is answered.
    pub fn is_it(&self, to: Key, id: ShareId) {
        self.net.say(&to, &(IS_IT, id.to_vec()));
    }

    pub fn it_is_not(&self, to: Key, id: ShareId) {
        self.net.say(&to, &(IT_IS_NOT, id.to_vec()));
    }

    /// All others are not wanted any more.
    pub fn only_offer(&self, to: impl Fn(&Key) -> bool) {
        let offers = self.net.offers.lock().expect("offers");
        let old: Vec<Key> = offers.keys().filter(|k| !to(k)).copied().collect();
        drop(offers);
        old.into_iter().for_each(|k| self.offer(k, None));
    }

    pub fn decline(&self, to: Key, n: u64) {
        let mut b = Vec::new();
        put(&mut b, n);
        self.net.say(&to, &(DECLINED, b));
    }

    /// The network may be another one now, or the device has slept.
    pub fn look_again(&self) {
        self.net.again.notify_waiters();
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        let _ = self.orders.send(Order::End);
        let Some(t) = self.thread.take() else { return };
        for _ in 0..30 {
            if t.is_finished() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Net {
    fn tell(&self, n: News) {
        self.news.lock().expect("news").push(n);
        (self.wake)();
    }

    fn knows(&self, who: &Key) -> bool {
        self.known.lock().expect("known").contains(who)
    }

    fn has_line(&self, to: &Key) -> bool {
        self.lines.lock().expect("lines").contains_key(to)
    }

    fn say(&self, to: &Key, message: &(u8, Vec<u8>)) {
        let lines = self.lines.lock().expect("lines");
        for l in lines.get(to).into_iter().flatten() {
            let _ = l.out.send(message.clone());
        }
    }
}

/// Where the others are in tests, as nobody else tells that there.
static HERE: Mutex<Option<HashMap<EndpointId, EndpointAddr>>> = Mutex::new(None);

async fn run(
    net: Arc<Net>,
    reach: Reach,
    key: SecretKey,
    mut orders: UnboundedReceiver<Order>,
) -> anyhow::Result<()> {
    let config = QuicTransportConfig::builder()
        .max_idle_timeout(Some(SILENCE.try_into()?))
        .max_concurrent_uni_streams(0u32.into())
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
    let endpoint = builder.alpns(vec![ALPN.to_vec()]).bind().await?;
    if reach == Reach::Here {
        let mut here = HERE.lock().expect("here");
        let addr = endpoint.addr();
        here.get_or_insert_default().insert(addr.id, addr);
    }
    tokio::spawn(accept(net.clone(), endpoint.clone()));
    let mut seeks: HashMap<Key, tokio::task::JoinHandle<()>> = HashMap::new();
    while let Some(Order::Known) = orders.recv().await {
        let known = net.known.lock().expect("known").clone();
        seeks.retain(|k, task| {
            let stays = known.contains(k);
            if !stays {
                task.abort();
            }
            stays
        });
        for k in &known {
            seeks
                .entry(*k)
                .or_insert_with(|| tokio::spawn(seek(net.clone(), endpoint.clone(), reach, *k)));
        }
        let lines = net.lines.lock().expect("lines");
        for (_, all) in lines.iter().filter(|(k, _)| !known.contains(*k)) {
            for l in all {
                l.connection.close(VarInt::from_u32(1), b"");
            }
        }
    }
    let _ = timeout(Duration::from_millis(250), endpoint.close()).await;
    Ok(())
}

/// Looks for somebody as long as they are a contact.
async fn seek(net: Arc<Net>, endpoint: Endpoint, reach: Reach, who: Key) {
    let Ok(id) = EndpointId::from_bytes(&who) else {
        return;
    };
    let mut pause = FIRST;
    loop {
        if !net.has_line(&who) {
            let known = |id| HERE.lock().expect("here").as_ref()?.get(id).cloned();
            let to = match reach {
                Reach::World => None,
                Reach::Here => known(&id),
            };
            let to = to.unwrap_or_else(|| EndpointAddr::new(id));
            let first = async {
                let c = endpoint.connect(to, ALPN).await?;
                let (send, recv) = c.open_bi().await?;
                anyhow::Ok((c, send, recv))
            };
            if let Ok(Ok((c, send, recv))) = timeout(Duration::from_secs(15), first).await
                && talk(&net, who, c, send, recv).await
            {
                pause = FIRST;
            }
        } else {
            pause = FIRST;
        }
        if timeout(pause, net.again.notified()).await.is_ok() {
            pause = FIRST;
        } else if !net.has_line(&who) {
            pause = (pause * 2).min(LAST);
        }
    }
}

async fn accept(net: Arc<Net>, endpoint: Endpoint) {
    while let Some(incoming) = endpoint.accept().await {
        let net = net.clone();
        tokio::spawn(async move {
            let Ok(Ok(c)) = timeout(Duration::from_secs(10), async { incoming.await }).await else {
                return;
            };
            let who = *c.remote_id().as_bytes();
            if !net.knows(&who) {
                c.close(VarInt::from_u32(1), b"");
                return;
            }
            if let Ok(Ok((send, recv))) = timeout(Duration::from_secs(10), c.accept_bi()).await {
                talk(&net, who, c, send, recv).await;
            }
        });
    }
}

/// Everything on one line, until it ends. True: they were really there.
async fn talk(
    net: &Arc<Net>,
    who: Key,
    connection: Connection,
    mut send: SendStream,
    mut recv: RecvStream,
) -> bool {
    let (out, mut rest) = unbounded_channel::<(u8, Vec<u8>)>();
    let n = net.next.fetch_add(1, Ordering::Relaxed);
    {
        let offers = net.offers.lock().expect("offers");
        let _ = out.send((HELLO, net.hello.lock().expect("hello").clone()));
        if let Some(o) = offers.get(&who) {
            let _ = out.send((OFFER, o.encode()));
        }
        let mut lines = net.lines.lock().expect("lines");
        lines.entry(who).or_default().push(Line {
            n,
            connection: connection.clone(),
            out,
        });
    }
    // It could have been removed in the meantime.
    if !net.knows(&who) {
        connection.close(VarInt::from_u32(1), b"");
    }
    let says = async {
        while let Some((kind, b)) = rest.recv().await {
            send.write_all(&(b.len() as u32).to_le_bytes()).await?;
            send.write_all(&[kind]).await?;
            send.write_all(&b).await?;
        }
        anyhow::Ok(())
    };
    let mut was_here = false;
    let hears = async {
        loop {
            let mut head = [0; 5];
            recv.read_exact(&mut head).await?;
            let [a, b, c, d, kind] = head;
            let long = u32::from_le_bytes([a, b, c, d]) as usize;
            ensure!(long <= MOST, "a message is too long");
            let mut b = vec![0; long];
            recv.read_exact(&mut b).await?;
            match kind {
                HELLO => {
                    was_here = true;
                    net.tell(News::Here(who, b));
                }
                OFFER => net.tell(News::Offer(who, Some(Offer::decode(&b)?))),
                NO_OFFER => net.tell(News::Offer(who, None)),
                IS_IT => net.tell(News::IsIt(who, Reader(&b).array()?)),
                IT_IS_NOT => net.tell(News::ItIsNot(who, Reader(&b).array()?)),
                DECLINED => net.tell(News::Declined(who, Reader(&b).whole()?)),
                _ => {}
            }
        }
        #[allow(unreachable_code)]
        anyhow::Ok(())
    };
    // Whoever is refused, or goes, is just not there.
    let _ = tokio::select! {
        d = says => d,
        d = hears => d,
    };
    connection.close(VarInt::from_u32(0), b"");
    let mut lines = net.lines.lock().expect("lines");
    if let Some(all) = lines.get_mut(&who) {
        all.retain(|l| l.n != n);
        if all.is_empty() {
            lines.remove(&who);
            net.tell(News::Gone(who));
        }
    }
    was_here
}
