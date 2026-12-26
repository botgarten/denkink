//! Christmas, planned by a person and three agents. The tree is the clock of the film: it is a bare line at first, and
//! whenever one sees it again there is more on it.

use super::over::Picture;
use super::{Film, Hand, P, ease};
use crate::board::Act;
use crate::brand::{self, BLUE, INK, PAPER};
use crate::font::Layout;
use crate::input::{Input, Tool};
use crate::logo;
use crate::settings::Nib;
use backend_capsule::Pattern;

/// A bar of the music at 100 beats a minute.
const BAR: f64 = 2.4;

/// Where the sheet with the tree lies, and how large it is.
const TREE: P = [82.0, 262.0];
const GREEN: [u8; 3] = [0x1c, 0x7c, 0x4c];
/// The right side of the tree, from its top down.
const SIDE: [P; 6] = [
    [172.0, 2.0],
    [246.0, 128.0],
    [214.0, 122.0],
    [294.0, 270.0],
    [252.0, 262.0],
    [340.0, 408.0],
];

fn mirror([x, y]: P) -> P {
    [344.0 - x, y]
}

/// All corners of the tree, from the top on around.
fn outline() -> Vec<P> {
    let mut all = SIDE.to_vec();
    all.push([172.0, 422.0]);
    all.extend(SIDE.iter().rev().map(|p| mirror(*p)));
    all
}

fn numbers(p: &[P]) -> String {
    let all: Vec<String> = p
        .iter()
        .map(|p| format!("[{:.1},{:.1}]", p[0], p[1]))
        .collect();
    format!("[{}]", all.join(","))
}

fn ball([x, y]: P, wide: f64, color: &str) -> String {
    format!(
        r#"{{"shape":"line","points":[[{x},{y}],[{},{y}]],"color":"{color}","width":{wide}}}"#,
        x + 0.2
    )
}

fn words(text: &str, at: P, letters: f64, color: &str) -> String {
    let [x, y] = at;
    format!(
        r#"{{"shape":"text","text":"{text}","at":[{x},{y}],"letters":{letters},"color":"{color}"}}"#
    )
}

fn boxed([x, y, w, h]: [f64; 4], color: &str, fill: &str, width: f64) -> String {
    format!(
        r#"{{"shape":"box","box":[{x},{y},{w},{h}],"color":"{color}","fill":"{fill}","width":{width}}}"#
    )
}

fn sketch(size: P, parts: &[String]) -> String {
    format!(
        r#""size":[{},{}],"parts":[{}]"#,
        size[0],
        size[1],
        parts.join(",")
    )
}

/// The tree after so many visits of the designer.
fn tree(step: usize) -> String {
    let mut all = vec![
        boxed([148.0, 412.0, 48.0, 56.0], "#8a5a34", "plain", 3.0),
        format!(
            r##"{{"shape":"line","closed":true,"points":{},"color":"#1c7c4c","width":4,"fill":"hatch","fill_color":"#1c7c4c"}}"##,
            numbers(&by_hand(&outline(), [0.0; 2]))
        ),
    ];
    let garlands: [(usize, &[P], &str); 4] = [
        (1, &[[132.0, 76.0], [170.0, 100.0], [226.0, 92.0]], "red"),
        (
            1,
            &[[96.0, 178.0], [160.0, 218.0], [258.0, 202.0]],
            "yellow",
        ),
        (2, &[[66.0, 268.0], [160.0, 318.0], [288.0, 292.0]], "red"),
        (
            2,
            &[[30.0, 368.0], [150.0, 398.0], [322.0, 376.0]],
            "yellow",
        ),
    ];
    for (from, way, color) in garlands {
        if step >= from {
            let p = numbers(way);
            all.push(format!(
                r#"{{"shape":"curve","points":{p},"color":"{color}","width":5}}"#
            ));
        }
    }
    let balls: [(usize, P, f64, &str); 13] = [
        (2, [150.0, 142.0], 24.0, "red"),
        (2, [206.0, 158.0], 20.0, "blue"),
        (2, [122.0, 250.0], 24.0, "blue"),
        (2, [226.0, 252.0], 26.0, "red"),
        (3, [174.0, 264.0], 20.0, "yellow"),
        (3, [96.0, 346.0], 26.0, "red"),
        (3, [172.0, 354.0], 24.0, "pink"),
        (3, [246.0, 346.0], 26.0, "blue"),
        (3, [178.0, 58.0], 16.0, "yellow"),
        (3, [292.0, 336.0], 18.0, "yellow"),
        (3, [58.0, 396.0], 16.0, "blue"),
        (3, [282.0, 398.0], 16.0, "red"),
        (3, [212.0, 400.0], 14.0, "yellow"),
    ];
    for (from, at, wide, color) in balls {
        if step >= from {
            all.push(ball(at, wide, color));
        }
    }
    if step >= 4 {
        let lights: [P; 14] = [
            [172.0, 36.0],
            [148.0, 86.0],
            [206.0, 98.0],
            [118.0, 194.0],
            [190.0, 214.0],
            [236.0, 206.0],
            [90.0, 288.0],
            [146.0, 314.0],
            [206.0, 314.0],
            [262.0, 300.0],
            [66.0, 380.0],
            [128.0, 394.0],
            [250.0, 390.0],
            [312.0, 380.0],
        ];
        for [x, y] in lights {
            all.push(format!(
                r#"{{"shape":"line","points":[[{x},{y}],[{},{y}]],"pen":"glow","color":"yellow","width":9}}"#,
                x + 0.3
            ));
        }
        for (b, c, ribbon) in [
            ([44.0, 424.0, 64.0, 44.0], "red", 76.0),
            ([112.0, 438.0, 34.0, 30.0], "blue", 129.0),
            ([206.0, 428.0, 48.0, 40.0], "pink", 230.0),
            ([260.0, 440.0, 58.0, 28.0], "green", 289.0),
        ] {
            all.push(boxed(b, c, "plain", 3.0));
            let p = numbers(&[[ribbon, b[1]], [ribbon, b[1] + b[3]]]);
            all.push(format!(
                r#"{{"shape":"line","points":{p},"color":"{c}","width":4}}"#
            ));
        }
    }
    sketch([344.0, 472.0], &all)
}

/// Six seats around the table, from above.
fn seats() -> String {
    let mut all = vec![
        words("Six at the table", [112.0, 0.0], 19.0, "ink"),
        r##"{"shape":"box","box":[58,76,264,112],"color":"#8a5a34","fill":"hatch","fill_color":"#c79a6b","width":3}"##.into(),
        r#"{"shape":"curve","points":[[100,133],[150,122],[190,136],[230,122],[280,133]],"color":"green","width":7}"#.into(),
    ];
    for x in [130.0, 190.0, 250.0] {
        all.push(format!(
            r#"{{"shape":"line","points":[[{x},130],[{x},116]],"color":"red","width":6}}"#
        ));
        all.push(format!(
            r#"{{"shape":"line","points":[[{x},108],[{x},107]],"pen":"glow","color":"yellow","width":7}}"#
        ));
    }
    let places: [(P, &str, P); 6] = [
        ([110.0, 92.0], "Mum", [92.0, 48.0]),
        ([190.0, 92.0], "Dad", [174.0, 48.0]),
        ([270.0, 92.0], "Ben", [254.0, 48.0]),
        ([110.0, 172.0], "Lea", [95.0, 200.0]),
        ([190.0, 172.0], "Anna", [168.0, 200.0]),
        ([270.0, 172.0], "me", [257.0, 200.0]),
    ];
    for ([x, y], name, at) in places {
        let c = if name == "Anna" { "green" } else { "ink" };
        let b = format!("[{},{},30,30]", x - 15.0, y - 15.0);
        all.push(format!(
            r#"{{"shape":"ellipse","box":{b},"color":"{c}","fill":"plain","width":2.5}}"#
        ));
        all.push(words(name, at, 17.0, c));
    }
    all.push(words("no meat here", [138.0, 222.0], 13.0, "green"));
    sketch([380.0, 244.0], &all)
}

/// What it costs, as bars. `less`: once everybody gives only one gift.
fn budget(less: bool) -> String {
    let mut all = vec![words("What it costs", [0.0, 0.0], 19.0, "ink")];
    let (base, scale) = (206.0, 0.38);
    let gifts = if less { 150.0 } else { 360.0 };
    for (i, (name, euros)) in [("Food", 180.0), ("Gifts", gifts), ("Tree", 60.0)]
        .into_iter()
        .enumerate()
    {
        let (x, h) = (14.0 + 92.0 * i as f64, euros * scale);
        if less && i == 1 {
            let old = 360.0 * scale;
            let p = numbers(&[
                [x, base - h],
                [x, base - old],
                [x + 66.0, base - old],
                [x + 66.0, base - h],
            ]);
            all.push(format!(
                r#"{{"shape":"line","points":{p},"color":"gray","width":1.5}}"#
            ));
        }
        let color = if less && i == 1 { "green" } else { "blue" };
        all.push(boxed([x, base - h, 66.0, h], color, "hatch", 3.0));
        all.push(words(
            &format!("€{euros}"),
            [x + 13.0, base - h - 22.0],
            16.0,
            color,
        ));
        all.push(words(name, [x + 14.0, base + 8.0], 15.0, "ink"));
    }
    all.push(r#"{"shape":"line","points":[[0,206],[278,206]],"color":"ink","width":3}"#.into());
    sketch([284.0, 236.0], &all)
}

/// Fewer corners than a machine would draw.
fn by_hand(corners: &[P], at: P) -> Vec<P> {
    let mut all = Vec::new();
    for w in corners.windows(2) {
        for k in 0..12 {
            let t = f64::from(k) / 12.0;
            let p = [0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * t);
            // It hangs a little between its corners.
            let sag = (t * std::f64::consts::PI).sin() * 5.0;
            all.push([
                at[0] + p[0] + (p[1] * 0.07).sin() * 2.2,
                at[1] + p[1] + sag + (p[0] * 0.05).sin() * 1.6,
            ]);
        }
    }
    let end = corners[corners.len() - 1];
    all.push([at[0] + end[0], at[1] + end[1]]);
    all
}

fn pen(f: &mut Film, color: [u8; 3], size: u8) {
    const WIDTHS: [f64; 6] = crate::cursor::WIDTHS_PT;
    let [r, g, b] = color;
    f.input(Input::Use(Tool::Brush));
    f.input(Input::Nib(Nib::Pen));
    f.input(Input::Ink(u32::from_be_bytes([r, g, b, 255])));
    f.input(Input::Size(size));
    f.hand = Hand::Pen(color, WIDTHS[usize::from(size)] / f.view().1);
}

fn card(title: &str, text: &str, more: &str) -> String {
    format!(r#"{{"title":"{title}","text":"{text}"{more}}}"#)
}

fn photo(name: &str) -> String {
    let dir = std::env::var("DEMO_FOOD").expect("DEMO_FOOD");
    let file = std::fs::read(format!("{dir}/{name}.jpg")).expect(name);
    rune_base64::STANDARD.encode(file)
}

pub fn play(f: &mut Film) {
    // A sheet of paper, and a wish.
    f.act(Act::Pattern(Pattern::Dots));
    f.flight.a = ([300.0, 300.0], 1.9);
    f.flight.b = f.flight.a;
    f.at = [420.0, 330.0];
    pen(f, INK, 2);
    f.until(0.35);
    f.write("Christmas", [70.0, 170.0], 74.0, 2.1);
    f.fly([270.0, 440.0], 1.6, 1.6);
    pen(f, GREEN, 2);
    f.go([TREE[0] + 172.0, TREE[1] + 2.0], 0.4);
    f.draw(&by_hand(&outline(), TREE), 2.2);
    pen(f, [0x8a, 0x5a, 0x34], 2);
    let trunk = [
        [148.0, 424.0],
        [150.0, 470.0],
        [195.0, 469.0],
        [196.0, 424.0],
    ];
    f.go([TREE[0] + trunk[0][0], TREE[1] + trunk[0][1]], 0.2);
    f.draw(&by_hand(&trunk, TREE), 0.5);

    // Three others sit down.
    f.fly([960.0, 540.0], 1.0, 1.2);
    f.hand = Hand::Arrow;
    f.until(3.0 * BAR);
    f.act(Act::OpenTable);
    f.captions.push((
        3.0 * BAR + 0.2,
        4.0 * BAR + 0.7,
        "Three agents sit down with you.",
    ));
    for (i, name) in ["scout", "skeptic", "designer"].into_iter().enumerate() {
        f.until(3.0 * BAR + 0.6 * (i + 1) as f64);
        f.t.b.hire(name);
        f.event("sit");
    }
    f.know("tree", "drawings", |v| v.to_string().contains("#1c7c4c"));

    // The first one gets something to do for the whole film.
    f.until(9.2);
    f.fly([330.0, 545.0], 1.5, 1.2);
    f.until(4.0 * BAR);
    f.say(
        "@designer decorate this tree,\na little every 20 seconds",
        [70.0, 790.0],
        3,
        2.1,
    );
    f.first = f.t.b.scene(&f.t.r).words.first().map(|w| w.group);
    f.later(12.4, "designer", "table_look", "", "{}");
    for (step, at) in [(1, 13.0), (2, 20.6), (3, 32.6), (4, 52.6)] {
        f.later(
            at,
            "designer",
            "sketch_change",
            "tree",
            format!(r#"{{"id":"$tree",{}}}"#, tree(step)),
        );
    }

    // Who comes.
    f.until(14.2);
    f.fly([880.0, 480.0], 1.7, 1.2);
    f.hand = Hand::Arrow;
    f.input(Input::Use(Tool::Card));
    f.go([840.0, 440.0], 0.6);
    f.click();
    f.hand = Hand::None;
    f.typing("", "Guests", 0.4);
    f.typing(
        "Guests\n",
        "Mum, Dad, Ben, Lea, me,\nand Anna: no meat",
        1.5,
    );
    f.act(Act::EndTyping);
    f.event("sent");

    // What there is to eat.
    f.know("guests", "cards", |v| v.to_string().contains("Guests"));
    f.say("@scout ideas for dinner?", [842.0, 378.0], 2, 1.0);
    f.later(f.now + 0.4, "scout", "table_look", "", "{}");
    f.fly([950.0, 470.0], 1.42, 2.2);
    let from = r#","near":"$guests","source":"https://commons.wikimedia.org","image":""#;
    for (i, (name, title, text)) in [
        ("goose", "Roast goose", "The classic."),
        ("fondue", "Cheese fondue", "One pot, no stress."),
        ("raclette", "Raclette", "Everybody cooks. Nobody hurries."),
        (
            "wellington",
            "Beetroot Wellington",
            "A feast, and no meat in it.",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let says = card(title, text, &format!("{from}{}\"", photo(name)));
        f.later(19.2 + 0.6 * i as f64, "scout", "card_add", name, says);
    }

    // They read what the others write.
    f.until(22.2);
    f.fly([950.0, 538.0], 1.24, 1.6);
    f.captions
        .push((23.5, 26.6, "They read each other's cards."));
    f.later(
        22.8,
        "skeptic",
        "card_add",
        "anna",
        card(
            "And Anna?",
            "She eats no meat. It says so on your list.",
            r#","on":"$goose""#,
        ),
    );
    f.later(
        24.4,
        "scout",
        "mark",
        "",
        r#"{"ids":["$goose"],"how":"cross","color":"red"}"#,
    );
    f.later(
        25.4,
        "scout",
        "mark",
        "",
        r#"{"ids":["$wellington"],"how":"circle","color":"green"}"#,
    );

    // They draw.
    f.until(26.6);
    f.close_words();
    f.fly([1480.0, 420.0], 1.6, 1.4);
    f.say("@designer draw the table + costs", [1370.0, 200.0], 2, 1.4);
    f.know("asked", "other_things", |v| v.to_string().contains("costs"));
    f.later(f.now + 0.3, "designer", "table_look", "", "{}");
    f.captions.push((29.4, 31.6, "They sketch."));
    f.later(
        29.6,
        "designer",
        "sketch_add",
        "seats",
        format!(r#"{{"near":"$asked",{}}}"#, seats()),
    );
    f.later(
        31.2,
        "designer",
        "sketch_add",
        "budget",
        format!(r#"{{"near":"$seats",{}}}"#, budget(false)),
    );
    f.later(
        33.4,
        "skeptic",
        "card_add",
        "twice",
        card(
            "Twice the food?",
            "The gifts cost twice as much as the dinner.",
            r#","on":"$budget""#,
        ),
    );
    f.later(
        35.2,
        "scout",
        "card_add",
        "one",
        card(
            "Draw names",
            "Everyone gives one gift, not five.",
            r#","on":"$twice""#,
        ),
    );
    f.later(
        37.0,
        "designer",
        "sketch_change",
        "budget",
        format!(r#"{{"id":"$budget",{}}}"#, budget(true)),
    );
    f.captions
        .push((36.4, 39.6, "And they change what they made."));

    f.until(30.9);
    f.fly([1480.0, 706.0], 1.5, 1.8);

    // All at once.
    f.until(39.6);
    f.close_words();
    f.fly([960.0, 540.0], 1.0, 1.6);
    f.say("@all what did we forget?", [456.0, 122.0], 3, 1.1);
    for agent in ["scout", "skeptic", "designer"] {
        f.later(f.now + 0.3, agent, "table_look", "", "{}");
    }
    f.later(
        42.4,
        "skeptic",
        "card_add",
        "batteries",
        card("Batteries", "Always batteries.", ""),
    );
    f.later(
        42.7,
        "designer",
        "card_add",
        "candles",
        card("Candles", "Three for the table, and matches.", ""),
    );
    f.later(
        43.0,
        "scout",
        "card_add",
        "ladder",
        card("A ladder", "For the star. Who puts it up?", ""),
    );

    // The person makes a mess, and somebody tidies up.
    f.until(44.4);
    f.close_words();
    f.captions.push((44.6, 47.2, "You make a mess."));
    f.hand = Hand::Arrow;
    f.input(Input::Use(Tool::Hand));
    for (name, by) in [
        ("fondue", [190.0, 120.0]),
        ("candles", [-160.0, 210.0]),
        ("raclette", [-260.0, -90.0]),
        ("batteries", [260.0, -160.0]),
    ] {
        let at = f.middle(name);
        f.push(at, by, 0.32);
    }
    f.input(Input::Use(Tool::Select));
    f.captions.push((47.8, 51.0, "They tidy up."));
    f.hand = Hand::None;
    // What is settled goes, and the rest gets a place.
    let settled = r#"{"ids":["$goose","$anna","$twice","$one"]}"#;
    f.later(47.7, "designer", "card_remove", "", settled);
    let columns = r#"{"groups":[
        {"heading":"Christmas Eve","cards":["$guests","$wellington","$seats"]},
        {"heading":"This week","cards":["$budget","$candles"]},
        {"heading":"The 23rd","cards":["$ladder","$batteries"]},
        {"heading":"Another year","cards":["$fondue","$raclette"]}]}"#;
    f.later(48.3, "designer", "card_order", "", columns);

    // The tree is full, but for one thing.
    f.until(51.0);
    f.fly([270.0, 420.0], 1.5, 1.5);
    f.until(53.3);
    f.first = None;
    f.close_words();
    f.input(Input::Use(Tool::Brush));
    f.input(Input::Nib(Nib::Glow));
    f.input(Input::Ink(u32::from_be_bytes([255, 200, 40, 255])));
    f.input(Input::Size(1));
    f.hand = Hand::Pen([240, 170, 20], 4.0);
    let star: Vec<P> = (0..=5)
        .map(|i| {
            let a = f64::from(i) * 0.8 * std::f64::consts::PI - std::f64::consts::FRAC_PI_2;
            [172.0 + 36.0 * a.cos(), -26.0 + 36.0 * a.sin()]
        })
        .collect();
    f.go([TREE[0] + star[0][0], TREE[1] + star[0][1]], 0.45);
    f.draw(&by_hand(&star, TREE), 1.1);
    f.until(23.0 * BAR);
    f.act(Act::CloseTable);
    f.act(Act::Dark(true));
    f.event("night");
    f.fly([330.0, 378.0], 1.42, 1.2);
    f.until(56.4);
    f.input(Input::Color(0));
    f.write("Merry", [74.0, 92.0], 74.0, 1.5);
    f.hand = Hand::None;
    f.event("merry");
    f.fly([318.0, 382.0], 1.5, 5.0);

    f.until(26.0 * BAR);
    f.end = Some(f.now);
    f.event("end");
    f.until(28.0 * BAR);
}

/// The end: night paper, the logo and the name. `off`: so much of the canvas is gone.
pub fn last(p: &mut Picture, off: f64, t: f64) {
    let light: [u8; 3] = [238, 240, 250];
    p.veil(brand::NIGHT, ease(off));
    let [w, h] = p.size.map(|v| v as f64);
    let there = |from: f64, long: f64| ease((t - from) / long);
    const SIDE: f64 = 176.0;
    let middle = [w / 2.0, h / 2.0 - 150.0];
    let corner = [middle[0] - SIDE / 2.0, middle[1] - SIDE / 2.0];
    p.tile(
        [corner[0], corner[1], SIDE, SIDE],
        logo::CORNER * SIDE,
        PAPER,
        there(0.6, 0.5),
    );
    let share = there(0.9, 0.9);
    if share > 0.0 {
        let line = logo::wave();
        let way: Vec<P> = (0..=60)
            .map(|i| logo::tip(&line, share * f64::from(i) / 60.0))
            .map(|q| [middle[0] + q[0] * SIDE, middle[1] + q[1] * SIDE])
            .collect();
        p.line(&way, logo::LINE * SIDE, INK, 1.0);
        let end = way[60];
        let r = logo::RING[0] * SIDE;
        p.edge(
            [end[0] - r, end[1] - r, 2.0 * r, 2.0 * r],
            r,
            logo::RING[1] * SIDE,
            INK,
            1.0,
        );
    }
    let em = 104.0;
    let wide = |s: &str| Layout::new(s, 0.0).size[0] * em;
    let left = w / 2.0 - (wide("Denk") + wide("ink")) / 2.0;
    p.text(
        "Denk",
        [left, h / 2.0 + 60.0],
        em,
        1.7,
        light,
        there(1.3, 0.5),
    );
    p.text(
        "ink",
        [left + wide("Denk"), h / 2.0 + 60.0],
        em,
        1.7,
        BLUE,
        there(1.5, 0.5),
    );
    p.text_middle(
        "Plan it together.",
        [w / 2.0, h / 2.0 + 140.0],
        40.0,
        1.2,
        light,
        there(1.9, 0.5),
    );
    let note = "The canvas is real. The agents' lines are scripted, and the waiting is cut.";
    p.text_middle(
        note,
        [w / 2.0, h - 70.0],
        22.0,
        1.1,
        [140, 146, 168],
        there(2.3, 0.5),
    );
}
