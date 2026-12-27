// Whoever agrees with the question gets a few answers, as in the app. Without this script they are there at once.
"use strict";
{
  const agree = document.getElementById("agree"), ways = document.getElementById("ways");
  ways.classList.add("waits");
  agree.hidden = false;
  agree.addEventListener("click", () => {
    ways.classList.remove("waits");
    agree.hidden = true;
    // The focus was on the button, which is gone. This also reads the answers aloud.
    ways.focus({ preventScroll: true });
  });
}
