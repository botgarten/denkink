// A small piece of the app on the page: draw, rest at the end of a stroke and it becomes neat, and go inside of it.
// How shapes are told apart is the same as in app/core/src/shapes.rs.
"use strict";
(() => {
  const hero = document.querySelector(".hero");
  const canvas = hero.querySelector("canvas");
  const pad = hero.querySelector(".pad");
  const words = hero.querySelector(".words");
  const [say, into, out, deep] = ["say", "in", "out", "deep"].map((id) => document.getElementById(id));
  const g = canvas.getContext("2d");
  if (!g) return;
  const calm = matchMedia("(prefers-reduced-motion: reduce)");

  const INK = "#1f2a4a", PAPER = "#fafaf7", BLUE = "#2676ff";
  // How it looks at each depth, and what is written there. The dot at the end of a text is the paper of the next one.
  const DEPTHS = [
    { paper: PAPER, ink: INK, pen: BLUE, text: "There is room in here" },
    { paper: "#ff4d94", ink: INK, pen: PAPER, text: "And in here" },
    { paper: "#ffd021", ink: INK, pen: BLUE, text: "Here as well" },
    { paper: "#18c077", ink: INK, pen: PAPER, text: "Still room" },
    { paper: "#11131c", ink: PAPER, pen: "#6fa5ff", text: "And so on." },
  ];
  // As in the app: how long to rest, how far away still is resting, and how long a line takes to become neat.
  const HOLD = 550, STILL = 2.5, GLIDE = 340;
  const WIDTH = 6, FAR = 1e11;

  let wide = 0, high = 0, ratio = 1;
  let view = { x: 0, y: 0, k: 1 };
  let strokes = [], texts = [], dots = [];
  let live = null, flight = null, show = null, target = null, asked = false, held = false;

  // --- Shapes ---

  const far = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
  const sub = (a, b) => [a[0] - b[0], a[1] - b[1]];
  function toLine(p, a, b) {
    const w = sub(b, a), q = sub(p, a);
    const t = Math.min(1, Math.max(0, (q[0] * w[0] + q[1] * w[1]) / (w[0] * w[0] + w[1] * w[1] || 1e-300)));
    return far(p, [a[0] + w[0] * t, a[1] + w[1] * t]);
  }
  const error = (points, line) =>
    points.reduce((sum, p) => {
      let least = Infinity;
      for (let i = 1; i < line.length; i++) least = Math.min(least, toLine(p, line[i - 1], line[i]));
      return sum + least;
    }, 0) / points.length;

  /** The fewest corners whose lines stay this close to all points. */
  function corners(points, near, to) {
    const a = points[0], b = points[points.length - 1];
    const closed = far(a, b) < near;
    let worst = 0, by = near;
    for (let i = 1; i < points.length - 1; i++) {
      const d = closed ? far(points[i], a) : toLine(points[i], a, b);
      if (d > by) [worst, by] = [i, d];
    }
    if (!worst) return void to.push(a);
    corners(points.slice(0, worst + 1), near, to);
    corners(points.slice(worst), near, to);
  }

  function rectangle(c) {
    for (let i = 0; i < 4; i++) {
      const u = sub(c[(i + 1) % 4], c[i]), v = sub(c[(i + 3) % 4], c[i]);
      if (Math.abs(u[0] * v[0] + u[1] * v[1]) / (Math.hypot(...u) * Math.hypot(...v) || 1) > 0.36) return null;
    }
    const m = [0, 1].map((k) => c.reduce((s, p) => s + p[k], 0) / 4);
    const side = (i) => {
      const a = sub(c[(i + 1) % 4], c[i]), b = sub(c[(i + 2) % 4], c[(i + 3) % 4]);
      return [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
    };
    const u = side(0), v = side(1);
    let w = Math.hypot(...u), h = Math.hypot(...v);
    if (Math.max(w / h, h / w) < 1.12) w = h = (w + h) / 2;
    let angle = w >= h ? Math.atan2(u[1], u[0]) : Math.atan2(-v[0], v[1]);
    const level = Math.round(angle / (Math.PI / 2)) * (Math.PI / 2);
    if (Math.abs(angle - level) < 0.14) angle = level;
    const hand = Math.sign(u[0] * v[1] - u[1] * v[0]), sin = Math.sin(angle), cos = Math.cos(angle);
    return [[-1, -1], [1, -1], [1, 1], [-1, 1], [-1, -1]].map(([x, y]) => {
      [x, y] = [(x * w) / 2, ((y * h) / 2) * hand];
      return [m[0] + x * cos - y * sin, m[1] + x * sin + y * cos];
    });
  }

  /** What was probably meant, from points on the screen: { line, closed } or { m, r }, or null. */
  function recognize(points) {
    let long = 0;
    for (let i = 1; i < points.length; i++) long += far(points[i - 1], points[i]);
    if (points.length < 3 || long < 24) return null;
    const a = points[0], b = points[points.length - 1];
    if (far(a, b) > long * 0.93) {
      const steep = (Math.atan2(Math.abs(b[1] - a[1]), Math.abs(b[0] - a[0])) * 180) / Math.PI;
      return { line: [a, steep < 5 ? [b[0], a[1]] : steep >= 85 ? [a[0], b[1]] : b] };
    }
    const low = [0, 1].map((k) => Math.min(...points.map((p) => p[k])));
    const top = [0, 1].map((k) => Math.max(...points.map((p) => p[k])));
    const size = far(low, top);
    let c = [];
    corners(points, size * 0.07, c);
    if (far(a, b) >= Math.max(long * 0.16, 10)) {
      c.push(b);
      return c.length <= 6 && error(points, c) < size * 0.02 ? { line: c } : null;
    }
    let r = [0, 1].map((k) => (top[k] - low[k]) / 2);
    const m = [0, 1].map((k) => (top[k] + low[k]) / 2);
    const ring = Array.from({ length: 49 }, (_, i) => {
      const t = (i / 48) * Math.PI * 2;
      return [m[0] + Math.cos(t) * r[0], m[1] + Math.sin(t) * r[1]];
    });
    const round = error(points, ring);
    // Where it begins is a corner only if the line bends there.
    while (c.length > 3 && far(c[0], c[c.length - 1]) < size * 0.16) c.pop();
    const n = c.length;
    const flat = n > 3 ? c.findIndex((p, i) => toLine(p, c[(i + n - 1) % n], c[(i + 1) % n]) < size * 0.06) : -1;
    if (flat >= 0) c.splice(flat, 1);
    let best = null;
    if (c.length === 3 || c.length === 4) {
      let line = [...c, c[0]].map((p) => [...p]);
      if (c.length === 4) line = rectangle(c) || line;
      else
        for (let i = 0; i < 3; i++) {
          const p = line[i], q = line[(i + 1) % 3];
          if (Math.atan2(Math.abs(q[1] - p[1]), Math.abs(q[0] - p[0])) < 0.12) {
            p[1] = q[1] = (p[1] + q[1]) / 2;
            line[3] = [...line[0]];
          }
        }
      best = [error(points, line), { line, closed: true }];
    }
    if (!best || round < best[0]) {
      if (Math.max(r[0] / r[1], r[1] / r[0]) < 1.18) r = [(r[0] + r[1]) / 2, (r[0] + r[1]) / 2];
      best = [round, { m, r, closed: true }];
    }
    return best[0] < size * 0.05 ? best[1] : null;
  }

  const drawn = ({ line, m, r }) =>
    line || Array.from({ length: 97 }, (_, i) => {
      const t = (i / 96) * Math.PI * 2;
      return [m[0] + Math.cos(t) * r[0], m[1] + Math.sin(t) * r[1]];
    });

  /** The same line as so many points, equally far from each other. */
  function spread(line, n) {
    const at = [0];
    for (let i = 1; i < line.length; i++) at.push(at[i - 1] + far(line[i - 1], line[i]));
    let i = 1;
    return Array.from({ length: n }, (_, j) => {
      const d = (at[at.length - 1] * j) / (n - 1);
      while (i < line.length - 1 && at[i] < d) i++;
      const t = Math.min(1, Math.max(0, (d - at[i - 1]) / (at[i] - at[i - 1] || 1)));
      return [0, 1].map((k) => line[i - 1][k] + (line[i][k] - line[i - 1][k]) * t);
    });
  }

  /** Turns a stroke into its shape. False if it is none. */
  function neaten(s) {
    const shape = recognize(s.points.map(toScreen));
    if (!shape) return false;
    const world = (p) => toWorld(p);
    const from = spread(s.points, 96);
    let to = spread(drawn(shape).map(world), 96);
    if (shape.closed) {
      // It begins somewhere else, or goes around the other way: the way with the least to go.
      const round = to.slice(0, -1), n = round.length;
      let best = Infinity, found = to;
      for (const all of [round, [...round].reverse()])
        for (let by = 0; by < n; by += 2) {
          let sum = 0;
          for (let i = 0; i < n; i += 5) sum += far(from[i], all[(i + by) % n]);
          if (sum < best) [best, found] = [sum, Array.from({ length: 96 }, (_, i) => all[(i + by) % n])];
        }
      to = found;
      const all = drawn(shape).map(world);
      s.box = [0, 1].flatMap((k) => [Math.min(...all.map((p) => p[k])), Math.max(...all.map((p) => p[k]))]);
    }
    if (shape.line) s.line = shape.line.map(world);
    else [s.m, s.r] = [world(shape.m), shape.r.map((v) => v / view.k)];
    s.glide = { from, to, since: performance.now() };
    if (calm.matches) s.glide = null;
    return true;
  }

  // --- The view ---

  const toScreen = (p) => [(p[0] - view.x) * view.k, (p[1] - view.y) * view.k];
  const toWorld = (p) => [p[0] / view.k + view.x, p[1] / view.k + view.y];

  /** Where one draws, without what is written above and below. */
  function room() {
    const h = hero.getBoundingClientRect(), p = pad.getBoundingClientRect();
    const all = p.height > h.height - 2;
    const top = p.top - h.top + (all ? 76 : 8), bottom = p.bottom - h.top - (all ? 88 : 8);
    return { x: p.left - h.left, y: top, w: p.width, h: bottom - top };
  }

  function fit([x0, x1, y0, y1], part) {
    const r = room();
    const k = Math.min((r.w * part) / (x1 - x0), (r.h * part) / (y1 - y0));
    return { k, x: (x0 + x1) / 2 - (r.x + r.w / 2) / k, y: (y0 + y1) / 2 - (r.y + r.h / 2) / k };
  }

  function fly(to) {
    if (calm.matches) view = to;
    else {
      const steps = Math.abs(Math.log2(to.k / view.k));
      flight = { from: view, to, since: performance.now(), long: Math.min(3400, 650 + 95 * steps) };
    }
    draw();
  }

  function along({ from, to, since, long }, now) {
    const t = Math.min(1, (now - since) / long);
    if (t === 1) return to;
    const soft = t * t * (3 - 2 * t);
    const k = from.k * (to.k / from.k) ** soft;
    if (Math.abs(to.k / from.k - 1) < 1e-3)
      return { k, x: from.x + (to.x - from.x) * soft, y: from.y + (to.y - from.y) * soft };
    // The one point that stays where it is, on the way from here to there.
    const still = (c) => (to[c] * to.k - from[c] * from.k) / (to.k - from.k);
    const at = (c) => still(c) - ((still(c) - from[c]) * from.k) / k;
    return { k, x: at("x"), y: at("y") };
  }

  function depth() {
    const seen = [[0, 0], [wide, 0], [0, high], [wide, high]];
    let n = 0;
    dots.forEach((d, i) => {
      const m = toScreen(d.m);
      if (seen.every((p) => far(p, m) < d.r * view.k)) n = i + 1;
    });
    return n;
  }

  // --- Drawing ---

  function grid(ink) {
    const level = Math.log(view.k) / Math.log(4);
    const part = level - Math.floor(level);
    for (const [space, strong] of [[32 * 4 ** part, 1], [8 * 4 ** part, part]]) {
      if (strong < 0.05) continue;
      const from = [view.x, view.y].map((v) => -((v * view.k) % space));
      g.globalAlpha = 0.17 * strong;
      g.fillStyle = ink;
      g.beginPath();
      for (let x = from[0]; x < wide + 2; x += space)
        for (let y = from[1]; y < high + 2; y += space) g.rect(x - 1, y - 1, 2, 2);
      g.fill();
    }
    g.globalAlpha = 1;
  }

  function trace(points, soft) {
    g.beginPath();
    g.moveTo(...points[0]);
    if (soft && points.length > 2) {
      for (let i = 1; i < points.length - 1; i++) {
        const p = points[i], q = points[i + 1];
        g.quadraticCurveTo(p[0], p[1], (p[0] + q[0]) / 2, (p[1] + q[1]) / 2);
      }
    }
    if (soft) g.lineTo(...points[points.length - 1]);
    else for (const p of points.slice(1)) g.lineTo(...p);
  }

  function stroke(s, now) {
    const width = s.width * view.k;
    // Too small to be seen, or one is so deep inside of it that its edges are far away.
    if (width < 0.02 || width > 4000) return false;
    g.strokeStyle = s.pen;
    g.lineWidth = width;
    let moving = false;
    if (s.glide) {
      const t = Math.min(1, (now - s.glide.since) / GLIDE), e = 1 - (1 - t) ** 3;
      const { from, to } = s.glide;
      trace(from.map((p, i) => toScreen([0, 1].map((k) => p[k] + (to[i][k] - p[k]) * e))));
      if (s.box) g.closePath();
      if (t === 1) s.glide = null;
      moving = true;
    } else if (s.m) {
      g.beginPath();
      g.ellipse(...toScreen(s.m), ...s.r.map((v) => v * view.k), 0, 0, Math.PI * 2);
    } else if (s.line) {
      trace(s.line.map(toScreen));
      if (s.box) g.closePath();
    } else trace(s.points.map(toScreen), true);
    g.stroke();
    return moving;
  }

  /** The ring of the pen, as in the sign of the app. */
  function pen(p, color) {
    g.strokeStyle = color;
    g.lineWidth = 1.8;
    g.beginPath();
    g.arc(p[0], p[1], 11, 0, Math.PI * 2);
    g.stroke();
  }

  let asleep = true;
  function draw() {
    if (asleep) {
      asleep = false;
      requestAnimationFrame(frame);
    }
  }

  function frame(now) {
    asleep = true;
    let again = false;
    if (flight) {
      view = along(flight, now);
      if (now - flight.since >= flight.long) {
        flight = null;
        tell();
      } else again = true;
    }
    if (show) again = play(now) || again;
    g.setTransform(ratio, 0, 0, ratio, 0, 0);
    g.lineCap = g.lineJoin = "round";
    const n = depth();
    g.fillStyle = DEPTHS[n].paper;
    g.fillRect(0, 0, wide, high);
    grid(DEPTHS[n].ink);
    for (let i = n; i < DEPTHS.length; i++) {
      const dot = dots[i - 1];
      if (i > n) {
        const r = dot && !show ? dot.r * view.k : 0;
        if (r < 0.2) break;
        g.fillStyle = DEPTHS[i].paper;
        g.beginPath();
        g.arc(...toScreen(dot.m), r, 0, Math.PI * 2);
        g.fill();
      }
      // What is in the first box is there once the box is.
      const t = !show && texts[i], size = t ? t.size * view.k : 0;
      if (size > 0.8 && size < 3000) {
        g.fillStyle = DEPTHS[i].ink;
        g.font = `700 ${size}px Denkink`;
        g.fillText(DEPTHS[i].text, ...toScreen(t.at));
      }
      for (const s of strokes) if (s.depth === i) again = stroke(s, now) || again;
    }
    if (live) pen(toScreen(live.points[live.points.length - 1]), live.pen);
    if (show) pen(show.at, INK);
    follow(n);
    if (again) draw();
  }

  /** What is on the page around the canvas goes with it. */
  function follow(n) {
    const away = view.k > 1.02;
    words.style.transform = `matrix(${Math.min(view.k, 60)},0,0,${Math.min(view.k, 60)},${-view.x * view.k},${-view.y * view.k})`;
    words.style.visibility = view.k > 50 ? "hidden" : "";
    words.inert = away;
    out.hidden = !away;
    hero.classList.toggle("dark", n === 4);
    document.body.classList.toggle("flood", n > 0);
    document.body.classList.toggle("night", n === 4);
    const zeros = Math.floor(Math.log10(view.k) + 1e-9);
    const is = !away ? "" : zeros < 1 ? `×${view.k.toFixed(1)}` : `×10<sup>${zeros}</sup>`;
    if (deep.innerHTML !== is) deep.innerHTML = is;
  }

  // --- What the page says ---

  function offer(what, name) {
    // A button that goes away would take the focus of the keyboard with it.
    held = held || [into, out].includes(document.activeElement);
    target = what;
    into.hidden = !what;
    if (what) into.textContent = name;
  }

  /** After a flight. */
  function tell() {
    const n = depth();
    out.hidden = view.k <= 1.02;
    if (view.k <= 1.02) {
      const last = strokes.filter((s) => s.box).pop();
      say.textContent = strokes.some((s) => s.own)
        ? "Draw on. A double click on a shape goes inside, too."
        : "Draw a box, and rest at its end. Or go inside this one.";
      offer(last && last.box, "Go inside");
    } else {
      const own = strokes.some((s) => s.own && s.box && isAround(s.box));
      if (own) {
        say.textContent = "There is room in here, too. Draw something.";
        offer(null);
      } else if (n === DEPTHS.length - 1) {
        say.textContent = "The app has no end. Only this page has one.";
        offer(null);
      } else {
        say.textContent = "Draw something in here, or go on.";
        offer(beyond(n), "Into the dot");
      }
    }
    if (held) (into.hidden ? out : into).focus({ preventScroll: true });
    held = false;
  }

  /** Whether one is inside: the box is about as large as what is seen. */
  function isAround([x0, x1, y0, y1]) {
    const w = (x1 - x0) * view.k, h = (y1 - y0) * view.k;
    const m = toScreen([(x0 + x1) / 2, (y0 + y1) / 2]), r = room();
    return Math.max(w / r.w, h / r.h) > 0.8 && w < r.w * 3 && Math.abs(m[0] - r.x - r.w / 2) < w / 2 && Math.abs(m[1] - r.y - r.h / 2) < h / 2;
  }

  /** The text in the next dot. */
  function beyond(n) {
    const t = texts[n + 1];
    return t && { text: t.box };
  }

  function go(what) {
    if (!what) return;
    offer(null);
    fly(what.text ? fit(what.text, room().w < 600 ? 0.8 : 0.6) : fit(what, 0.94));
    if (!flight) tell();
  }

  // --- The first box ---

  /** Texts in dots in texts. */
  function write([x0, x1, y0, y1]) {
    texts = [];
    dots = [];
    let m = [(x0 + x1) / 2, (y0 + y1) / 2], width = (x1 - x0) * 0.62;
    for (const { text } of DEPTHS) {
      g.font = "700 100px Denkink";
      // The dot is as wide as a line of these letters, and its room is a little more.
      const long = g.measureText(text).width / 100 + 0.24;
      const size = width / long;
      const at = [m[0] - width / 2, m[1] + size * 0.3];
      texts.push({ size, at, box: [at[0], at[0] + width, at[1] - size * 0.8, at[1] + size * 0.2] });
      const r = size * 0.095;
      dots.push({ m: [at[0] + width - size * 0.13, at[1] - size * 0.02], r });
      m = dots[dots.length - 1].m;
      width = r * 0.35;
    }
    dots.pop();
  }

  /** A box as a hand would draw it. */
  function begin() {
    const r = room(), small = r.w < 600;
    const w = small ? r.w * 0.56 : Math.min(330, r.w * 0.25), h = w * 0.6;
    const x = small ? r.x + (r.w - w) / 2 : r.x + r.w * 0.76 - w / 2;
    const y = small ? r.y + (r.h - h) / 2 : r.y + r.h * 0.72 - h / 2;
    const c = [[-0.03, 0.02], [1.02, -0.02], [0.99, 1.03], [0.01, 0.98], [0.02, -0.07]];
    const rough = spread(c.map(([u, v]) => [x + u * w, y + v * h]), 90);
    const points = rough.map(([a, b], i) => [
      a + 2.6 * Math.sin(i * 0.41) + 1.6 * Math.sin(i * 0.93 + 1),
      b + 2.6 * Math.sin(i * 0.37 + 2) + 1.5 * Math.sin(i * 1.07),
    ]);
    const s = { points: [], width: WIDTH, pen: INK, depth: 0 };
    strokes = [s];
    write([x, x + w, y, y + h]);
    if (calm.matches) return finish(s, points);
    show = { s, points, at: points[0], since: performance.now() + 500 };
    draw();
  }

  function play(now) {
    const { s, points, since } = show;
    const t = (now - since) / 1500;
    if (t < 1) {
      const soft = t <= 0 ? 0 : t * t * (3 - 2 * t);
      s.points = points.slice(0, Math.max(1, Math.ceil(soft * points.length)));
      show.at = s.points[s.points.length - 1];
      return true;
    }
    s.points = points;
    if (now - since < 1500 + HOLD) return true;
    finish(s, points);
    return true;
  }

  function finish(s, points) {
    show = null;
    s.points = points;
    neaten(s);
    // Now it is known how large it really is.
    if (s.box) write(s.box);
    if (view.k === 1) tell();
    draw();
  }

  // --- The hand ---

  let timer = 0;
  const place = (e) => {
    const h = canvas.getBoundingClientRect();
    return [e.clientX - h.left, e.clientY - h.top];
  };

  function rest() {
    if (!live || !neaten(live)) return;
    const s = live;
    end();
    if (s.box) {
      say.textContent = "Neat. Now go inside.";
      offer(s.box, "Go inside");
    } else say.textContent = "Neat. Draw a box or a circle, and you can go inside.";
  }

  function end() {
    clearTimeout(timer);
    live = null;
    draw();
  }

  pad.addEventListener("pointerdown", (e) => {
    if (!e.isPrimary || e.button || flight) return;
    if (show) finish(show.s, show.points);
    const n = depth();
    live = { points: [toWorld(place(e))], still: place(e), width: WIDTH / view.k, pen: DEPTHS[n].pen, depth: n, own: true };
    strokes.push(live);
    draw();
    pad.setPointerCapture(e.pointerId);
  });
  pad.addEventListener("pointermove", (e) => {
    if (!live || !e.isPrimary) return;
    const all = e.getCoalescedEvents ? e.getCoalescedEvents() : [];
    for (const one of all.length ? all : [e]) {
      const p = place(one);
      if (far(p, toScreen(live.points[live.points.length - 1])) >= 1.5) live.points.push(toWorld(p));
    }
    if (far(place(e), live.still) > STILL) {
      live.still = place(e);
      clearTimeout(timer);
      timer = setTimeout(rest, HOLD);
    }
    draw();
  });
  pad.addEventListener("pointerup", () => {
    if (!live) return;
    const s = live;
    end();
    if (s.points.length < 3) strokes.splice(strokes.indexOf(s), 1);
    else if (!asked && recognize(s.points.map(toScreen))) {
      asked = true;
      say.textContent = "Almost. Hold still at the end, and only then let go.";
    }
  });
  pad.addEventListener("pointercancel", () => {
    if (live) strokes.splice(strokes.indexOf(live), 1);
    end();
  });
  pad.addEventListener("dblclick", (e) => {
    const p = toWorld(place(e));
    const around = strokes.filter(({ box: b }) => b && p[0] > b[0] && p[0] < b[1] && p[1] > b[2] && p[1] < b[3] && !isAround(b));
    around.sort((a, b) => a.box[1] - a.box[0] - (b.box[1] - b.box[0]));
    if (around[0]) go(around[0].box);
  });
  // Two fingers on a trackpad, as in the app. Scrolling still scrolls the page.
  pad.addEventListener("wheel", (e) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    if (live) return;
    flight = null;
    const p = place(e), m = toWorld(p);
    const k = Math.min(FAR, Math.max(1, view.k * Math.exp(-e.deltaY * 0.012)));
    view = k === 1 ? { x: 0, y: 0, k } : { k, x: m[0] - p[0] / k, y: m[1] - p[1] / k };
    tell();
    draw();
  }, { passive: false });

  into.addEventListener("click", () => go(target));
  function home() {
    offer(null);
    fly({ x: 0, y: 0, k: 1 });
    if (!flight) tell();
  }
  out.addEventListener("click", home);
  addEventListener("keydown", (e) => {
    if (e.key === "Escape" && view.k > 1) home();
  });

  function size() {
    const h = hero.getBoundingClientRect();
    if (Math.abs(h.width - wide) < 1 && Math.abs(h.height - high) < 1) return;
    const turned = Math.abs(h.width - wide) >= 1;
    [wide, high, ratio] = [h.width, h.height, Math.min(devicePixelRatio || 1, 2)];
    canvas.width = Math.round(wide * ratio);
    canvas.height = Math.round(high * ratio);
    if (turned && strokes.length && !strokes.some((s) => s.own)) {
      [view, flight, show] = [{ x: 0, y: 0, k: 1 }, null, null];
      begin();
    }
    draw();
  }
  size();
  new ResizeObserver(size).observe(hero);
  document.fonts.load("700 100px Denkink").catch(() => {}).then(begin);
})();
