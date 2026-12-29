{
  const root = document.documentElement;
  const known = root.dataset.schemes.trim().split(" ");
  let kept = {};
  try { kept = JSON.parse(localStorage.getItem("look")) || {}; } catch {}
  root.dataset.scheme = known.includes(kept.scheme) ? kept.scheme : "odist";
  const wanted = matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  root.dataset.mode = ["light", "dark"].includes(kept.mode) ? kept.mode : wanted;
}
