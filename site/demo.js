// Animated before → after demo. The "after" is real `curator` output for the "before".
// render(t) draws the frame at time t (ms) from scratch, so the page loop and the GIF recorder
// (demo.html?t=<ms>) show exactly the same frames.
(function () {
  const BEFORE = [
    "import {useEffect, useState} from 'react';",
    "import {openOrder} from '../store/orders';",
    "import {Text, Pressable} from 'react-native';",
    "import {useDispatch} from 'react-redux';",
    "import {Badge} from './Badge';",
    "",
    "export function OrderCard({order}) {",
    "  const handlePress = () => dispatch(openOrder(order.id));",
    "  const [expanded, setExpanded] = useState(false);",
    "  useEffect(() => {",
    "    if (order.isNew) setExpanded(true);",
    "  }, [order.isNew]);",
    "  const dispatch = useDispatch();",
    "  const total = `£${order.total.toFixed(2)}`;",
    "  return (",
    "    <Pressable onPress={handlePress}>",
    "      <Text>{order.name}</Text>",
    "      {expanded && <Text>{total}</Text>}",
    "    </Pressable>",
    "  );",
    "}",
  ];
  const AFTER = [
    ["imports", "import {useEffect, useState} from 'react';"],
    ["imports", "import {Text, Pressable} from 'react-native';"],
    ["", ""],
    ["imports", "import {useDispatch} from 'react-redux';"],
    ["", ""],
    ["imports", "import {openOrder} from '../store/orders';"],
    ["", ""],
    ["", "export function OrderCard({order}) {"],
    ["store", "  const dispatch = useDispatch();"],
    ["", ""],
    ["state", "  const [expanded, setExpanded] = useState(false);"],
    ["", ""],
    ["derived", "  const total = `£${order.total.toFixed(2)}`;"],
    ["", ""],
    ["effects", "  useEffect(() => {"],
    ["effects", "    if (order.isNew) setExpanded(true);"],
    ["effects", "  }, [order.isNew]);"],
    ["", ""],
    ["handlers", "  const handlePress = () => dispatch(openOrder(order.id));"],
    ["", ""],
    ["render", "  return ("],
    ["render", "    <Pressable onPress={handlePress}>"],
    ["render", "      <Text>{order.name}</Text>"],
    ["render", "      {expanded && <Text>{total}</Text>}"],
    ["render", "    </Pressable>"],
    ["render", "  );"],
    ["", "}"],
  ];
  const COLOR = { imports: "#64748B", store: "#8B5CF6", state: "#22D3EE", derived: "#F59E0B", effects: "#A78BFA", handlers: "#22D3EE", render: "#F8FAFC" };
  const LINE = 22, TOP = 16;
  const T = { loop: 6400, run: 1100, strike: 1100, fadeOut: 1600, move: 2000, moveLen: 1100, labels: 3100, done: 3200, end: 5900, shown: 300 };

  function esc(s) { return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;"); }
  function paint(s) {
    return esc(s)
      .replace(/('[^']*'|`[^`]*`)/g, '<span class="s">$1</span>')
      .replace(/\b(import|from|export|function|const|return|if)\b/g, '<span class="k">$1</span>')
      .replace(/\b(useEffect|useState|useDispatch|dispatch|openOrder|setExpanded)\b(?=\()/g, '<span class="f">$1</span>')
      .replace(/(&lt;\/?)(Pressable|Text)\b/g, '$1<span class="t">$2</span>');
  }
  const clamp = (x) => Math.max(0, Math.min(1, x));
  const ease = (x) => (x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2);

  function mount(root) {
    root.classList.add("demo");
    root.innerHTML = `
      <div class="demo-head"><span class="demo-file">OrderCard.tsx</span><span class="demo-status"></span></div>
      <div class="demo-body" style="height:${TOP * 2 + LINE * AFTER.length}px"></div>`;
    const body = root.querySelector(".demo-body");
    const status = root.querySelector(".demo-status");
    const lines = [];
    const landed = []; // after-line → time its line has landed
    BEFORE.forEach((text, b) => {
      if (!text) return;
      const a = AFTER.findIndex(([, t]) => t === text);
      const el = document.createElement("div");
      el.className = "demo-line";
      el.innerHTML = paint(text);
      body.appendChild(el);
      lines.push({ el, b, a, stagger: b * 14 });
      if (a >= 0) landed[a] = T.move + b * 14 + T.moveLen;
    });
    const marks = [];
    let prev = null;
    AFTER.forEach(([tag], a) => {
      if (!tag) return;
      const bar = document.createElement("div");
      bar.className = "demo-bar";
      bar.style.cssText = `top:${TOP + a * LINE}px;background:${COLOR[tag]}`;
      body.appendChild(bar);
      marks.push({ el: bar, at: landed[a] ?? T.labels });
      if (tag !== prev) {
        const lab = document.createElement("div");
        lab.className = "demo-label";
        lab.textContent = tag;
        lab.style.cssText = `top:${TOP + a * LINE}px;color:${COLOR[tag]}`;
        body.appendChild(lab);
        marks.push({ el: lab, at: landed[a] ?? T.labels });
      }
      prev = tag;
    });

    function render(t) {
      t = ((t % T.loop) + T.loop) % T.loop;
      const fade = t < 300 ? t / 300 : t > T.end ? 1 - clamp((t - T.end) / 400) : 1;
      body.style.opacity = fade;
      for (const l of lines) {
        const from = TOP + l.b * LINE;
        if (l.a < 0) {
          // removed: turns red and is struck through, then fades out
          l.el.classList.toggle("gone", t >= T.strike);
          l.el.style.transform = `translateY(${from}px)`;
          l.el.style.opacity = 1 - clamp((t - T.fadeOut) / 400);
          continue;
        }
        const to = TOP + l.a * LINE;
        const p = ease(clamp((t - T.move - l.stagger) / T.moveLen));
        l.el.style.transform = `translateY(${from + (to - from) * p}px)`;
        l.el.style.opacity = 1;
      }
      // Each section label shows as soon as its line has landed, and stays to the end.
      for (const m of marks) m.el.style.opacity = clamp((t - m.at + 150) / 250);
      status.className = "demo-status" + (t >= T.done ? " ok" : t >= T.run ? " run" : "");
      status.textContent = t >= T.done ? "✓ curated · removed unused import `Badge`" : t >= T.run ? "$ curator OrderCard.tsx" : "before";
    }
    return render;
  }

  window.CuratorDemo = { mount, loop: T.loop };

  document.querySelectorAll("[data-curator-demo]").forEach((root) => {
    const render = mount(root);
    const fixed = new URLSearchParams(location.search).get("t");
    if (fixed !== null) return render(Number(fixed));
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return render(T.done + 1000);
    let start = null, visible = false, raf = 0;
    const tick = (now) => {
      if (start === null) start = now;
      render(now - start + T.shown);
      raf = visible ? requestAnimationFrame(tick) : 0;
    };
    render(T.shown); // start past the loop's fade-in, so the code shows before the animation runs
    new IntersectionObserver(([e]) => {
      visible = e.isIntersecting;
      if (visible && !raf) { start = null; raf = requestAnimationFrame(tick); }
    }, { threshold: 0.3 }).observe(root);
  });
})();
