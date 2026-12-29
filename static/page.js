{
  const root = document.documentElement;
  const shot = document.getElementById("shot");
  const schemes = [...document.querySelectorAll("[data-pick]")];
  const modes = [...document.querySelectorAll("[data-turn]")];
  const more = document.getElementById("more");
  const show = () => {
    const { scheme, mode } = root.dataset;
    schemes.forEach(b => b.setAttribute("aria-pressed", b.dataset.pick === scheme));
    modes.forEach(b => b.setAttribute("aria-pressed", b.dataset.turn === mode));
    more?.firstElementChild.classList.toggle("chosen", !!more.querySelector("[aria-pressed=true]"));
    if (shot) shot.src = `img/schemes/${scheme}-${mode}.webp`;
  };
  const change = (name, value) => {
    root.dataset[name] = value;
    const { scheme, mode } = root.dataset;
    try { localStorage.setItem("look", JSON.stringify({ scheme, mode })); } catch {}
    show();
  };
  schemes.forEach(b => b.addEventListener("click", () => change("scheme", b.dataset.pick)));
  modes.forEach(b => b.addEventListener("click", () => change("mode", b.dataset.turn)));
  show();
  if (more) {
    const close = () => { more.open = false; };
    more.addEventListener("click", event => {
      if (!event.target.closest("[data-pick]")) return;
      close();
      more.firstElementChild.focus();
    });
    more.addEventListener("keydown", event => {
      if (event.key !== "Escape") return;
      close();
      more.firstElementChild.focus();
    });
    document.addEventListener("click", event => { if (!more.contains(event.target)) close(); });
  }

  for (const table of document.querySelectorAll(".paper table")) {
    const box = document.createElement("div");
    box.className = "wide";
    table.replaceWith(box);
    box.append(table);
  }

  for (const pre of document.querySelectorAll("pre")) {
    const box = document.createElement("div");
    const copy = document.createElement("button");
    box.className = "code";
    pre.tabIndex = 0;
    copy.type = "button";
    copy.textContent = "Copy";
    copy.addEventListener("click", async () => {
      await navigator.clipboard.writeText(pre.textContent);
      copy.textContent = "Copied";
      setTimeout(() => { copy.textContent = "Copy"; }, 1500);
    });
    pre.replaceWith(box);
    box.append(pre, copy);
  }

  const pictures = [...document.querySelectorAll(".gallery a")];
  const large = document.getElementById("large");
  let at = 0;
  const enlarge = index => {
    at = (index + pictures.length) % pictures.length;
    const title = pictures[at].querySelector("b").textContent;
    const shows = pictures[at].querySelector("img").alt;
    const picture = document.getElementById("picture");
    picture.src = pictures[at].href;
    picture.alt = shows;
    document.getElementById("caption").textContent = title;
    if (!large.open) large.showModal();
  };
  pictures.forEach((picture, index) => picture.addEventListener("click", event => {
    if (event.ctrlKey || event.metaKey || event.shiftKey) return;
    event.preventDefault();
    enlarge(index);
  }));
  if (large) {
    document.getElementById("before").addEventListener("click", () => enlarge(at - 1));
    document.getElementById("after").addEventListener("click", () => enlarge(at + 1));
    document.getElementById("close").addEventListener("click", () => large.close());
    large.addEventListener("click", event => { if (event.target === large) large.close(); });
    large.addEventListener("keydown", event => {
      if (event.key === "ArrowLeft") enlarge(at - 1);
      if (event.key === "ArrowRight") enlarge(at + 1);
    });
  }

  const get = document.getElementById("get");
  const offer = (system, name) => {
    const row = document.querySelector(`[data-system="${system}"]`);
    row.classList.add("yours");
    get.href = row.querySelector("a").href;
    get.textContent = `Download for ${name}`;
  };
  const choose = async () => {
    const agent = navigator.userAgent;
    if (/Android|iPhone|iPad/.test(agent)) return;
    if (/Windows/.test(agent)) {
      const facts = await navigator.userAgentData?.getHighEntropyValues(["architecture"]);
      offer(facts?.architecture === "arm" ? "windows-arm" : "windows-x86", "Windows");
    } else if (/Mac OS X/.test(agent)) {
      get.textContent = "Download for Mac";
    } else if (/Linux/.test(agent)) {
      offer("linux", "Linux");
    }
  };
  const tell = async () => {
    const answer = await fetch("https://api.github.com/repos/superarsenic/odist/releases/latest");
    if (!answer.ok) return;
    const release = await answer.json();
    document.getElementById("version").textContent = `Version ${release.tag_name.replace(/^v/, "")}`;
  };
  if (get) {
    choose().catch(() => {});
    tell().catch(() => {});
  }
}
