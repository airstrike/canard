// Five quick clicks on the logo, as in the app.
const logo = document.querySelector(".logo");
const quack = document.querySelector(".quack");
let clicks = [];
let timer;

logo.addEventListener("click", () => {
  const now = Date.now();
  clicks = [...clicks.filter((at) => now - at < 2000), now];
  if (clicks.length < 5) return;
  clicks = [];
  quack.textContent = "Quack!";
  clearTimeout(timer);
  timer = setTimeout(() => (quack.textContent = ""), 2000);
});
