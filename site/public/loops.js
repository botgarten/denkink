// The silent scenes play while they are seen, without controls: a press stops them. Without this script, or for
// somebody who wants less motion, they are still pictures with controls.
"use strict";
if (!matchMedia("(prefers-reduced-motion: reduce)").matches && "IntersectionObserver" in window) {
  const stopped = new WeakSet();
  const seen = new IntersectionObserver((all) => {
    for (const { target: v, isIntersecting } of all) {
      if (!isIntersecting) v.pause();
      // A browser may refuse, as in power saving mode. Then it can be started by hand.
      else if (!stopped.has(v)) v.play().catch((e) => { v.controls = e.name === "NotAllowedError"; });
    }
  }, { threshold: 0.35 });
  for (const v of document.querySelectorAll("video.loop")) {
    const toggle = () => {
      if (v.paused) { stopped.delete(v); v.play(); } else { stopped.add(v); v.pause(); }
      v.title = v.paused ? "Play" : "Pause";
    };
    v.controls = false;
    v.tabIndex = 0;
    v.title = "Pause";
    v.style.cursor = "pointer";
    v.addEventListener("click", () => { if (!v.controls) toggle(); });
    v.addEventListener("keydown", (e) => {
      if (v.controls || (e.key !== " " && e.key !== "Enter")) return;
      e.preventDefault();
      toggle();
    });
    seen.observe(v);
  }
}
