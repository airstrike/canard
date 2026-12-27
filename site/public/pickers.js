// A choice goes on once its picture can be drawn, so that the picture fades and
// whatever follows the choice fades with it. Without this, the style sheet swaps
// them.
function picker(name, pane) {
  const inputs = [...pane.querySelectorAll(`input[name="${name}"]`)];
  const pictures = [...pane.querySelectorAll(".shots picture")];
  const fades = new Map();
  const chosen = () => inputs.find((input) => input.checked).value;

  // Fetch and decode the picture of a choice: the one that this window uses.
  async function prepare(choice, priority) {
    const picture = pane.querySelector(`.shot-${choice}`);
    const image = picture.querySelector("img");
    if (!picture.classList.contains("ready")) image.fetchPriority = priority;
    image.loading = "eager";
    // A picture that fails to load shows its description.
    await image.decode().catch(() => {});
    picture.classList.add("ready");
  }

  async function show(priority) {
    const choice = chosen();
    await prepare(choice, priority);
    if (choice !== chosen() || choice === pane.dataset[name]) return;
    // All fade from what they are now, so that together they stay one whole
    // picture. A transition would hurry those that turn back halfway.
    const from = pictures.map((picture) => Number(getComputedStyle(picture).opacity));
    pane.dataset[name] = choice;
    pictures.forEach((picture, index) => {
      const to = picture.classList.contains(`shot-${choice}`) ? 1 : 0;
      fades.get(picture)?.cancel();
      if (from[index] === to) return;
      const frames = { opacity: [from[index], to], visibility: ["visible", "visible"] };
      fades.set(picture, picture.animate(frames, { duration: 300 }));
    });
  }

  for (const input of inputs) input.addEventListener("change", () => show("high"));

  return {
    show,
    async prepareAll() {
      for (const input of inputs) await prepare(input.value, "low");
    },
  };
}

const themes = picker("theme", document.querySelector(".top"));
const views = picker("view", document.querySelector(".views"));
themes.show("high");

// Keep the previews near the foot of the page lazy until a visitor switches.
const activity = document.querySelector(".activity");
activity.dataset.activity = activity.querySelector(":checked").value;
activity.querySelector(`.shot-${activity.dataset.activity}`).classList.add("ready");
picker("activity", activity);

// The others follow, one by one, when the page has all it needs.
async function prepareAll() {
  if (navigator.connection?.saveData) return;
  await views.show("low");
  await themes.prepareAll();
  await views.prepareAll();
}

const later = window.requestIdleCallback ?? ((then) => setTimeout(then, 200));
if (document.readyState === "complete") later(prepareAll);
else window.addEventListener("load", () => later(prepareAll), { once: true });
