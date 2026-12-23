// Which download the button starts. This runs before the page is drawn, so that
// the button doesn't change. Without a guess it only opens the list.
function guess() {
  const { userAgent, userAgentData, maxTouchPoints } = navigator;
  if (userAgentData?.mobile || /Android|CrOS|iPhone|iPad|iPod|Mobile/.test(userAgent)) return null;
  const platform = userAgentData?.platform;
  // An iPad says that it is a Mac, but no Mac has a touch screen.
  if (platform === "macOS" || (!platform && /Macintosh/.test(userAgent))) return maxTouchPoints > 1 ? null : "macos";
  if (platform === "Windows" || (!platform && /Windows NT/.test(userAgent))) return "windows";
  if (platform === "Linux" || (!platform && /X11|Wayland/.test(userAgent))) {
    return userAgent.match(/Linux (x86_64|aarch64)/)?.[0].toLowerCase().replace(" ", "-") ?? null;
  }
  return null;
}

const page = document.documentElement;
const system = guess();
if (system) page.dataset.system = system;

// Chrome says x86_64 on every Linux, and the truth only when it is asked.
if (system === "linux-x86_64") {
  navigator.userAgentData?.getHighEntropyValues?.(["architecture", "bitness"]).then(
    ({ architecture, bitness }) => {
      if (architecture !== "arm") return;
      if (bitness === "64") page.dataset.system = "linux-aarch64";
      else delete page.dataset.system;
    },
    () => {},
  );
}

// The list closes like any menu.
const lists = () => document.querySelectorAll(".get details[open]");
document.addEventListener("click", (event) => {
  for (const list of lists()) {
    if (!list.contains(event.target) || event.target.closest(".list a")) list.open = false;
  }
});
document.addEventListener("focusin", (event) => {
  for (const list of lists()) if (!list.contains(event.target)) list.open = false;
});
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  for (const list of lists()) {
    list.open = false;
    list.querySelector("summary").focus();
  }
});
