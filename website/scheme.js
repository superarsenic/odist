{
  let kept = null;
  try { kept = localStorage.getItem("scheme"); } catch {}
  const wanted = matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  document.documentElement.dataset.scheme = ["light", "dark", "naysayer"].includes(kept) ? kept : wanted;
}
