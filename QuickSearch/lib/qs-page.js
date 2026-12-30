// The Quick Search page (template.html): an answer with its follow-ups, or the history (index.html). In Rondell's
// panel (http://qs.localhost, window.ipc) a turn streams in as the worker pushes it (window.qsStream, called by
// answer.rs); in a plain browser a pending page checks its file every 2 s instead. Each turn renders on its own, so
// streaming, finishing or failing one never rebuilds the others (selection and open source lists stay).
// Architecture: docs/answer-panel.md.
(function () {
  "use strict";
  const data = JSON.parse(document.getElementById("qs-data").textContent);
  const root = document.documentElement;
  const app = document.getElementById("app");
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const safeUrl = (u) => (/^https?:\/\//i.test(u || "") ? u : "#");
  // In an answer only these are links (they open in the browser); anything else, a relative page too, is inert text
  const isLink = (u) => /^(https?:|mailto:)/i.test(String(u || "").trim());
  // Reduced motion: Settings → System → Reduce motion alone (html.calm, filled in or by qsLook)
  const still = { get matches() { return root.classList.contains("calm"); } };
  // Screen readers hear the status line ("Searching…", "Writing…") and how a turn ended from one live region that stays put
  // while the turns re-render; the streaming text itself is not read out piece by piece (the article is aria-busy)
  const sr = document.getElementById("sr-live");
  const announce = (s) => { if (sr && sr.textContent !== s) sr.textContent = s; };
  const siteName = (host) => {
    const p = (host || "").split(".");
    if (p.length > 2 && p[p.length - 1].length === 2 && p[p.length - 2].length <= 3) return p[p.length - 3];
    return p.length > 1 ? p[p.length - 2] : host;
  };
  // A site's dot: its first letter (nothing is fetched from the web)
  const letter = (host) => esc((siteName(host) || "?").charAt(0) || "?");
  const fmtDate = (iso) => {
    const d = new Date(iso);
    return isNaN(d) ? "" : d.toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" }) +
      " · " + d.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
  };
  const usd = (n) => (n === 0 ? "$0" : n < 0.01 ? "<$0.01" : "$" + n.toFixed(n < 1 ? 3 : 2));
  // Attached files are listed by name only, under the question
  const files = data.files || [];
  // Files for the next follow-up (pasted or dropped on the composer): {name, size, data (base64)}
  let attached = [];
  // label: "<pill label> · <model name>"; the model's name goes above each answer
  const cut = (data.label || "").lastIndexOf(" · ");
  // The conversation's title for the panel's header (or the top row in a browser): the page doesn't have the small
  // model's yet (Rondell puts it in later), so its first question's start, cut like pure::short_title
  const shortTitle = (q) => {
    const words = (String(q || "").split("\n").map((l) => l.trim()).find(Boolean) || "").split(/\s+/).filter(Boolean).join(" ");
    const chars = [...words];
    if (chars.length <= 60) return words;
    const cut59 = chars.slice(0, 59).join(""), sp = cut59.lastIndexOf(" ");
    return (sp >= 30 ? cut59.slice(0, sp) : cut59).replace(/[ ,;:.\-]+$/, "") + "…";
  };
  const title = data.kind === "index" ? "History" : String(data.title || "").trim() || shortTitle(data.question) || "Quick Search";
  const modelName = cut >= 0 ? data.label.slice(cut + 3) : "";

  // What the panel shows follows Settings → Chat panel (panel.view: advanced, simple or minimal)
  const applyLook = (view, size) => {
    if (size) root.dataset.size = size;
    if (view) root.dataset.view = view;
  };
  applyLook("", "");
  // The answer's typeface (panel.font, Settings → Chat panel → Font): only --answer-font, as one CSS-quoted family, so a
  // name can never become CSS of its own; Geist, a bad name or an unfilled mark keep the template's. A face that is gone
  // falls to Geist through the list.
  const applyFont = (name) => {
    const f = typeof name === "string" ? name.trim() : "";
    if (!f || f === "Geist" || [...f].length > 100 || /[\u0000-\u001f\u007f-\u009f]/.test(f) || f.startsWith("__QS_")) root.style.removeProperty("--answer-font");
    else root.style.setProperty("--answer-font", '"' + f.replace(/\\/g, "\\\\").replace(/"/g, '\\"') + '", "Geist", system-ui, sans-serif');
  };
  applyFont(root.dataset.font);
  // Source icons (panel.favicons) turned off drop the favicons shown (only letters stay); turned on, the next rows get them
  const applyFavicons = (on) => {
    root.dataset.favicons = on ? "on" : "off";
    if (!on) document.querySelectorAll("img.fav").forEach((i) => i.remove());
  };
  // Rondell restyles an open page when Settings change (text size, details, font, source icons, Reduce motion)
  window.qsLook = (view, size, font, favicons, calm) => {
    applyLook(view, size);
    if (font !== undefined) applyFont(font);
    if (typeof favicons === "boolean") applyFavicons(favicons);
    if (calm !== undefined) root.classList.toggle("calm", calm === true);
    fitComposer();
  };

  // RustyFiles' look changed on an open page (Rondell's src/look.rs): light or dark; its colours and text size come with
  // look.css (panel.rs RELOOK says when), and the composer takes its height again
  addEventListener("look", () => fitComposer());
  window.qsTheme = (theme) => {
    root.dataset.theme = theme;
    if (root.hasAttribute("data-openui-theme")) root.setAttribute("data-openui-theme", theme);
  };

  const copyIcon = '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M 19.4 20 H 9.6 C 9.269 20 9 19.731 9 19.4 V 9.6 C 9 9.269 9.269 9 9.6 9 H 19.4 C 19.731 9 20 9.269 20 9.6 V 19.4 C 20 19.731 19.731 20 19.4 20 Z M 15 9 V 4.6 C 15 4.269 14.731 4 14.4 4 H 4.6 C 4.269 4 4 4.269 4 4.6 V 14.4 C 4 14.731 4.269 15 4.6 15 H 9"/></svg>';
  const checkIcon = '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M 5 13 L 9 17 L 19 7"/></svg>';
  const trashIcon = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M 20 9 L 18.005 20.346 C 17.837 21.303 17.006 22 16.035 22 H 7.965 C 6.994 22 6.163 21.303 5.995 20.346 L 4 9 M 21 6 L 15.375 6 M 3 6 L 8.625 6 M 8.625 6 V 4 C 8.625 2.895 9.52 2 10.625 2 H 13.375 C 14.48 2 15.375 2.895 15.375 4 V 6 M 8.625 6 L 15.375 6"/></svg>';
  const searchIcon = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M 17 17 L 21 21 M 3 11 C 3 15.418 6.582 19 11 19 C 13.213 19 15.216 18.102 16.664 16.649 C 18.108 15.202 19 13.205 19 11 C 19 6.582 15.418 3 11 3 C 6.582 3 3 6.582 3 11 Z"/></svg>';
  // Provider logos for the model row, from src/icons.rs (brand colours; OpenAI's mark is the text colour)
  const LOGOS = {
    claude: ["#D97757", "M4.709 15.955l4.72-2.647.08-.23-.08-.128H9.2l-.79-.048-2.698-.073-2.339-.097-2.266-.122-.571-.121L0 11.784l.055-.352.48-.321.686.06 1.52.103 2.278.158 1.652.097 2.449.255h.389l.055-.157-.134-.098-.103-.097-2.358-1.596-2.552-1.688-1.336-.972-.724-.491-.364-.462-.158-1.008.656-.722.881.06.225.061.893.686 1.908 1.476 2.491 1.833.365.304.145-.103.019-.073-.164-.274-1.355-2.446-1.446-2.49-.644-1.032-.17-.619a2.97 2.97 0 01-.104-.729L6.283.134 6.696 0l.996.134.42.364.62 1.414 1.002 2.229 1.555 3.03.456.898.243.832.091.255h.158V9.01l.128-1.706.237-2.095.23-2.695.08-.76.376-.91.747-.492.584.28.48.685-.067.444-.286 1.851-.559 2.903-.364 1.942h.212l.243-.242.985-1.306 1.652-2.064.73-.82.85-.904.547-.431h1.033l.76 1.129-.34 1.166-1.064 1.347-.881 1.142-1.264 1.7-.79 1.36.073.11.188-.02 2.856-.606 1.543-.28 1.841-.315.833.388.091.395-.328.807-1.969.486-2.309.462-3.439.813-.042.03.049.061 1.549.146.662.036h1.622l3.02.225.79.522.474.638-.079.485-1.215.62-1.64-.389-3.829-.91-1.312-.329h-.182v.11l1.093 1.068 2.006 1.81 2.509 2.33.127.578-.322.455-.34-.049-2.205-1.657-.851-.747-1.926-1.62h-.128v.17l.444.649 2.345 3.521.122 1.08-.17.353-.608.213-.668-.122-1.374-1.925-1.415-2.167-1.143-1.943-.14.08-.674 7.254-.316.37-.729.28-.607-.461-.322-.747.322-1.476.389-1.924.315-1.53.286-1.9.17-.632-.012-.042-.14.018-1.434 1.967-2.18 2.945-1.726 1.845-.414.164-.717-.37.067-.662.401-.589 2.388-3.036 1.44-1.882.93-1.086-.006-.158h-.055L4.132 18.56l-1.13.146-.487-.456.061-.746.231-.243 1.908-1.312-.006.006z"],
    gemini: ["#3186FF", "M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z"],
    openai: ["currentColor", "M9.205 8.658v-2.26c0-.19.072-.333.238-.428l4.543-2.616c.619-.357 1.356-.523 2.117-.523 2.854 0 4.662 2.212 4.662 4.566 0 .167 0 .357-.024.547l-4.71-2.759a.797.797 0 00-.856 0l-5.97 3.473zm10.609 8.8V12.06c0-.333-.143-.57-.429-.737l-5.97-3.473 1.95-1.118a.433.433 0 01.476 0l4.543 2.617c1.309.76 2.189 2.378 2.189 3.948 0 1.808-1.07 3.473-2.76 4.163zM7.802 12.703l-1.95-1.142c-.167-.095-.239-.238-.239-.428V5.899c0-2.545 1.95-4.472 4.591-4.472 1 0 1.927.333 2.712.928L8.23 5.067c-.285.166-.428.404-.428.737v6.898zM12 15.128l-2.795-1.57v-3.33L12 8.658l2.795 1.57v3.33L12 15.128zm1.796 7.23c-1 0-1.927-.332-2.712-.927l4.686-2.712c.285-.166.428-.404.428-.737v-6.898l1.974 1.142c.167.095.238.238.238.428v5.233c0 2.545-1.974 4.472-4.614 4.472zm-5.637-5.303l-4.544-2.617c-1.308-.761-2.188-2.378-2.188-3.948A4.482 4.482 0 014.21 6.327v5.423c0 .333.143.571.428.738l5.947 3.449-1.95 1.118a.432.432 0 01-.476 0zm-.262 3.9c-2.688 0-4.662-2.021-4.662-4.519 0-.19.024-.38.047-.57l4.686 2.71c.286.167.571.167.856 0l5.97-3.448v2.26c0 .19-.07.333-.237.428l-4.543 2.616c-.619.357-1.356.523-2.117.523zm5.899 2.83a5.947 5.947 0 005.827-4.756C22.287 18.339 24 15.84 24 13.296c0-1.665-.713-3.282-1.998-4.448.119-.5.19-.999.19-1.498 0-3.401-2.759-5.947-5.946-5.947-.642 0-1.26.095-1.88.31A5.962 5.962 0 0010.205 0a5.947 5.947 0 00-5.827 4.757C1.713 5.447 0 7.945 0 10.49c0 1.666.713 3.283 1.998 4.448-.119.5-.19 1-.19 1.499 0 3.401 2.759 5.946 5.946 5.946.642 0 1.26-.095 1.88-.309a5.96 5.96 0 004.162 1.713z"],
    deepseek: ["#4D6BFE", "M23.748 4.482c-.254-.124-.364.113-.512.234-.051.039-.094.09-.137.136-.372.397-.806.657-1.373.626-.829-.046-1.537.214-2.163.848-.133-.782-.575-1.248-1.247-1.548-.352-.156-.708-.311-.955-.65-.172-.241-.219-.51-.305-.774-.055-.16-.11-.323-.293-.35-.2-.031-.278.136-.356.276-.313.572-.434 1.202-.422 1.84.027 1.436.633 2.58 1.838 3.393.137.093.172.187.129.323-.082.28-.18.552-.266.833-.055.179-.137.217-.329.14a5.526 5.526 0 01-1.736-1.18c-.857-.828-1.631-1.742-2.597-2.458a11.365 11.365 0 00-.689-.471c-.985-.957.13-1.743.388-1.836.27-.098.093-.432-.779-.428-.872.004-1.67.295-2.687.684a3.055 3.055 0 01-.465.137 9.597 9.597 0 00-2.883-.102c-1.885.21-3.39 1.102-4.497 2.623C.082 8.606-.231 10.684.152 12.85c.403 2.284 1.569 4.175 3.36 5.653 1.858 1.533 3.997 2.284 6.438 2.14 1.482-.085 3.133-.284 4.994-1.86.47.234.962.327 1.78.397.63.059 1.236-.03 1.705-.128.735-.156.684-.837.419-.961-2.155-1.004-1.682-.595-2.113-.926 1.096-1.296 2.746-2.642 3.392-7.003.05-.347.007-.565 0-.845-.004-.17.035-.237.23-.256a4.173 4.173 0 001.545-.475c1.396-.763 1.96-2.015 2.093-3.517.02-.23-.004-.467-.247-.588zM11.581 18c-2.089-1.642-3.102-2.183-3.52-2.16-.392.024-.321.471-.235.763.09.288.207.486.371.739.114.167.192.416-.113.603-.673.416-1.842-.14-1.897-.167-1.361-.802-2.5-1.86-3.301-3.307-.774-1.393-1.224-2.887-1.298-4.482-.02-.386.093-.522.477-.592a4.696 4.696 0 011.529-.039c2.132.312 3.946 1.265 5.468 2.774.868.86 1.525 1.887 2.202 2.891.72 1.066 1.494 2.082 2.48 2.914.348.292.625.514.891.677-.802.09-2.14.11-3.054-.614zm1-6.44a.306.306 0 01.415-.287.302.302 0 01.2.288.306.306 0 01-.31.307.303.303 0 01-.304-.308zm3.11 1.596c-.2.081-.399.151-.59.16a1.245 1.245 0 01-.798-.254c-.274-.23-.47-.358-.552-.758a1.73 1.73 0 01.016-.588c.07-.327-.008-.537-.239-.727-.187-.156-.426-.199-.688-.199a.559.559 0 01-.254-.078c-.11-.054-.2-.19-.114-.358.028-.054.16-.186.192-.21.356-.202.767-.136 1.146.016.352.144.618.408 1.001.782.391.451.462.576.685.914.176.265.336.537.445.848.067.195-.019.354-.25.452z"],
    mistral: ["#FA500F", "M3.428 3.4h3.429v3.428h3.429v3.429h-.002 3.431V6.828h3.427V3.4h3.43v13.714H24v3.429H13.714v-3.428h-3.428v-3.429h-3.43v3.428h3.43v3.429H0v-3.429h3.428V3.4zm10.286 13.715h3.428v-3.429h-3.427v3.429z"],
    xai: ["currentColor", "M6.469 8.776L16.512 23h-4.464L2.005 8.776H6.47zm-.004 7.9l2.233 3.164L6.467 23H2l4.465-6.324zM22 2.582V23h-3.659V7.764L22 2.582zM22 1l-9.952 14.095-2.233-3.163L17.533 1H22z"],
    groq: ["#F55036", "M12.036 2c-3.853-.035-7 3-7.036 6.781-.035 3.782 3.055 6.872 6.908 6.907h2.42v-2.566h-2.292c-2.407.028-4.38-1.866-4.408-4.23-.029-2.362 1.901-4.298 4.308-4.326h.1c2.407 0 4.358 1.915 4.365 4.278v6.305c0 2.342-1.944 4.25-4.323 4.279a4.375 4.375 0 01-3.033-1.252l-1.851 1.818A7 7 0 0012.029 22h.092c3.803-.056 6.858-3.083 6.879-6.816v-6.5C18.907 4.963 15.817 2 12.036 2z"],
    moonshot: ["currentColor", "M1.052 16.916l9.539 2.552a21.007 21.007 0 00.06 2.033l5.956 1.593a11.997 11.997 0 01-5.586.865l-.18-.016-.044-.004-.084-.009-.094-.01a11.605 11.605 0 01-.157-.02l-.107-.014-.11-.016a11.962 11.962 0 01-.32-.051l-.042-.008-.075-.013-.107-.02-.07-.015-.093-.019-.075-.016-.095-.02-.097-.023-.094-.022-.068-.017-.088-.022-.09-.024-.095-.025-.082-.023-.109-.03-.062-.02-.084-.025-.093-.028-.105-.034-.058-.019-.08-.026-.09-.031-.066-.024a6.293 6.293 0 01-.044-.015l-.068-.025-.101-.037-.057-.022-.08-.03-.087-.035-.088-.035-.079-.032-.095-.04-.063-.028-.063-.027a5.655 5.655 0 01-.041-.018l-.066-.03-.103-.047-.052-.024-.096-.046-.062-.03-.084-.04-.086-.044-.093-.047-.052-.027-.103-.055-.057-.03-.058-.032a6.49 6.49 0 01-.046-.026l-.094-.053-.06-.034-.051-.03-.072-.041-.082-.05-.093-.056-.052-.032-.084-.053-.061-.039-.079-.05-.07-.047-.053-.035a7.785 7.785 0 01-.054-.036l-.044-.03-.044-.03a6.066 6.066 0 01-.04-.028l-.057-.04-.076-.054-.069-.05-.074-.054-.056-.042-.076-.057-.076-.059-.086-.067-.045-.035-.064-.052-.074-.06-.089-.073-.046-.039-.046-.039a7.516 7.516 0 01-.043-.037l-.045-.04-.061-.053-.07-.062-.068-.06-.062-.058-.067-.062-.053-.05-.088-.084a13.28 13.28 0 01-.099-.097l-.029-.028-.041-.042-.069-.07-.05-.051-.05-.053a6.457 6.457 0 01-.168-.179l-.08-.088-.062-.07-.071-.08-.042-.049-.053-.062-.058-.068-.046-.056a7.175 7.175 0 01-.027-.033l-.045-.055-.066-.082-.041-.052-.05-.064-.02-.025a11.99 11.99 0 01-1.44-2.402zm-1.02-5.794l11.353 3.037a20.468 20.468 0 00-.469 2.011l10.817 2.894a12.076 12.076 0 01-1.845 2.005L.657 15.923l-.016-.046-.035-.104a11.965 11.965 0 01-.05-.153l-.007-.023a11.896 11.896 0 01-.207-.741l-.03-.126-.018-.08-.021-.097-.018-.081-.018-.09-.017-.084-.018-.094c-.026-.141-.05-.283-.071-.426l-.017-.118-.011-.083-.013-.102a12.01 12.01 0 01-.019-.161l-.005-.047a12.12 12.12 0 01-.034-2.145zm1.593-5.15l11.948 3.196c-.368.605-.705 1.231-1.01 1.875l11.295 3.022c-.142.82-.368 1.612-.668 2.365l-11.55-3.09L.124 10.26l.015-.1.008-.049.01-.067.015-.087.018-.098c.026-.148.056-.295.088-.442l.028-.124.02-.085.024-.097c.022-.09.045-.18.07-.268l.028-.102.023-.083.03-.1.025-.082.03-.096.026-.082.031-.095a11.896 11.896 0 011.01-2.232zm4.442-4.4L17.352 4.59a20.77 20.77 0 00-1.688 1.721l7.823 2.093c.267.852.442 1.744.513 2.665L2.106 5.213l.045-.065.027-.04.04-.055.046-.065.055-.076.054-.072.064-.086.05-.065.057-.073.055-.07.06-.074.055-.069.065-.077.054-.066.066-.077.053-.06.072-.082.053-.06.067-.074.054-.058.073-.078.058-.06.063-.067.168-.17.1-.098.059-.056.076-.071a12.084 12.084 0 012.272-1.677zM12.017 0h.097l.082.001.069.001.054.002.068.002.046.001.076.003.047.002.06.003.054.002.087.005.105.007.144.011.088.007.044.004.077.008.082.008.047.005.102.012.05.006.108.014.081.01.042.006.065.01.207.032.07.012.065.011.14.026.092.018.11.022.046.01.075.016.041.01L14.7.3l.042.01.065.015.049.012.071.017.096.024.112.03.113.03.113.032.05.015.07.02.078.024.073.023.05.016.05.016.076.025.099.033.102.036.048.017.064.023.093.034.11.041.116.045.1.04.047.02.06.024.041.018.063.026.04.018.057.025.11.048.1.046.074.035.075.036.06.028.092.046.091.045.102.052.053.028.049.026.046.024.06.033.041.022.052.029.088.05.106.06.087.051.057.034.053.032.096.059.088.055.098.062.036.024.064.041.084.056.04.027.062.042.062.043.023.017c.054.037.108.075.161.114l.083.06.065.048.056.043.086.065.082.064.04.03.05.041.086.069.079.065.085.071c.712.6 1.353 1.283 1.909 2.031L7.222.994l.062-.027.065-.028.081-.034.086-.035c.113-.045.227-.09.341-.131l.096-.035.093-.033.084-.03.096-.031c.087-.03.176-.058.264-.085l.091-.027.086-.025.102-.03.085-.023.1-.026L9.04.37l.09-.023.091-.022.095-.022.09-.02.098-.021.091-.02.095-.018.092-.018.1-.018.091-.016.098-.017.092-.014.097-.015.092-.013.102-.013.091-.012.105-.012.09-.01.105-.01c.093-.01.186-.018.28-.024l.106-.008.09-.005.11-.006.093-.004.1-.004.097-.002.099-.002.197-.002z"],
    minimax: ["#F03B5D", "M16.278 2c1.156 0 2.093.927 2.093 2.07v12.501a.74.74 0 00.744.709.74.74 0 00.743-.709V9.099a2.06 2.06 0 012.071-2.049A2.06 2.06 0 0124 9.1v6.561a.649.649 0 01-.652.645.649.649 0 01-.653-.645V9.1a.762.762 0 00-.766-.758.762.762 0 00-.766.758v7.472a2.037 2.037 0 01-2.048 2.026 2.037 2.037 0 01-2.048-2.026v-12.5a.785.785 0 00-.788-.753.785.785 0 00-.789.752l-.001 15.904A2.037 2.037 0 0113.441 22a2.037 2.037 0 01-2.048-2.026V18.04c0-.356.292-.645.652-.645.36 0 .652.289.652.645v1.934c0 .263.142.506.372.638.23.131.514.131.744 0a.734.734 0 00.372-.638V4.07c0-1.143.937-2.07 2.093-2.07zm-5.674 0c1.156 0 2.093.927 2.093 2.07v11.523a.648.648 0 01-.652.645.648.648 0 01-.652-.645V4.07a.785.785 0 00-.789-.78.785.785 0 00-.789.78v14.013a2.06 2.06 0 01-2.07 2.048 2.06 2.06 0 01-2.071-2.048V9.1a.762.762 0 00-.766-.758.762.762 0 00-.766.758v3.8a2.06 2.06 0 01-2.071 2.049A2.06 2.06 0 010 12.9v-1.378c0-.357.292-.646.652-.646.36 0 .653.29.653.646V12.9c0 .418.343.757.766.757s.766-.339.766-.757V9.099a2.06 2.06 0 012.07-2.048 2.06 2.06 0 012.071 2.048v8.984c0 .419.343.758.767.758.423 0 .766-.339.766-.758V4.07c0-1.143.937-2.07 2.093-2.07z"],
    zai: ["currentColor", "M12.105 2L9.927 4.953H.653L2.83 2h9.276zM23.254 19.048L21.078 22h-9.242l2.174-2.952h9.244zM24 2L9.264 22H0L14.736 2H24z"],
    together: ["#0F6FFF", "M23.197 4.503A6 6 0 0015 2.307a5.973 5.973 0 00-2.995 4.933l5.996.008v.515h-5.996c.039.937.298 1.87.8 2.74a6 6 0 1010.39-6zM.805 4.5A6 6 0 003 12.697a5.972 5.972 0 005.77.127L5.779 7.627l.446-.257 2.997 5.192A6 6 0 10.804 4.5zM12 23.894a6 6 0 005.999-6c0-2.13-1.1-3.996-2.775-5.06l-3.005 5.189-.444-.258 2.997-5.192A6 6 0 1012 23.894z"],
    fireworks: ["#5019C5", "M14.8 5l-2.801 6.795L9.195 5H7.397l3.072 7.428a1.64 1.64 0 003.038.002L16.598 5H14.8zm1.196 10.352l5.124-5.244-.699-1.669-5.596 5.739a1.664 1.664 0 00-.343 1.807 1.642 1.642 0 001.516 1.012L16 17l8-.02-.699-1.669-7.303.041h-.002zM2.88 10.104l.699-1.669 5.596 5.739c.468.479.603 1.189.343 1.807a1.643 1.643 0 01-1.516 1.012l-8-.018-.002.002.699-1.669 7.303.042-5.122-5.246z"],
    huggingface: ["#FFD21E", "M16.781 3.277c2.997 1.704 4.844 4.851 4.844 8.258 0 .995-.155 1.955-.443 2.857a1.332 1.332 0 011.125.4 1.41 1.41 0 01.2 1.723c.204.165.352.385.428.632l.017.062c.06.222.12.69-.2 1.166.244.37.279.836.093 1.236-.255.57-.893 1.018-2.128 1.5l-.202.078-.131.048c-.478.173-.89.295-1.061.345l-.086.024c-.89.243-1.808.375-2.732.394-1.32 0-2.3-.36-2.923-1.067a9.852 9.852 0 01-3.18.018C9.778 21.647 8.802 22 7.494 22a11.249 11.249 0 01-2.541-.343l-.221-.06-.273-.08a16.574 16.574 0 01-1.175-.405c-1.237-.483-1.875-.93-2.13-1.501-.186-.4-.151-.867.093-1.236a1.42 1.42 0 01-.2-1.166c.069-.273.226-.516.447-.694a1.41 1.41 0 01.2-1.722c.233-.248.557-.391.917-.407l.078-.001a9.385 9.385 0 01-.44-2.85c0-3.407 1.847-6.554 4.844-8.258a9.822 9.822 0 019.687 0zM4.188 14.758c.125.687 2.357 2.35 2.14 2.707-.19.315-.796-.239-.948-.386l-.041-.04-.168-.147c-.561-.479-2.304-1.9-2.74-1.432-.43.46.119.859 1.055 1.42l.784.467.136.083c1.045.643 1.12.84.95 1.113-.188.295-3.07-2.1-3.34-1.083-.27 1.011 2.942 1.304 2.744 2.006-.2.7-2.265-1.324-2.685-.537-.425.79 2.913 1.718 2.94 1.725l.16.04.175.042c1.227.284 3.565.65 4.435-.604.673-.973.64-1.709-.248-2.61l-.057-.057c-.945-.928-1.495-2.288-1.495-2.288l-.017-.058-.025-.072c-.082-.22-.284-.639-.63-.584-.46.073-.798 1.21.12 1.933l.05.038c.977.721-.195 1.21-.573.534l-.058-.104-.143-.25c-.463-.799-1.282-2.111-1.739-2.397-.532-.332-.907-.148-.782.541zm14.842-.541c-.533.335-1.563 2.074-1.94 2.751a.613.613 0 01-.687.302.436.436 0 01-.176-.098.303.303 0 01-.049-.06l-.014-.028-.008-.02-.007-.019-.003-.013-.003-.017a.289.289 0 01-.004-.048c0-.12.071-.266.25-.427.026-.024.054-.047.084-.07l.047-.036c.022-.016.043-.032.063-.049.883-.71.573-1.81.131-1.917l-.031-.006-.056-.004a.368.368 0 00-.062.006l-.028.005-.042.014-.039.017-.028.015-.028.019-.036.027-.023.02c-.173.158-.273.428-.31.542l-.016.054s-.53 1.309-1.439 2.234l-.054.054c-.365.358-.596.69-.702 1.018-.143.437-.066.868.21 1.353.055.097.117.195.187.296.882 1.275 3.282.876 4.494.59l.286-.07.25-.074c.276-.084.736-.233 1.2-.42l.188-.077.065-.028.064-.028.124-.056.081-.038c.529-.252.964-.543.994-.827l.001-.036a.299.299 0 00-.037-.139c-.094-.176-.271-.212-.491-.168l-.045.01c-.044.01-.09.024-.136.04l-.097.035-.054.022c-.559.23-1.238.705-1.607.745h.006a.452.452 0 01-.05.003h-.024l-.024-.003-.023-.005c-.068-.016-.116-.06-.14-.142a.22.22 0 01-.005-.1c.062-.345.958-.595 1.713-.91l.066-.028c.528-.224.97-.483.985-.832v-.04a.47.47 0 00-.016-.098c-.048-.18-.175-.251-.36-.251-.785 0-2.55 1.36-2.92 1.36-.025 0-.048-.007-.058-.024a.6.6 0 01-.046-.088c-.1-.238.068-.462 1.06-1.066l.209-.126c.538-.32 1.01-.588 1.341-.831.29-.212.475-.406.503-.6l.003-.028c.008-.113-.038-.227-.147-.344a.266.266 0 00-.07-.054l-.034-.015-.013-.005a.403.403 0 00-.13-.02c-.162 0-.369.07-.595.18-.637.313-1.431.952-1.826 1.285l-.249.215-.033.033c-.08.078-.288.27-.493.386l-.071.037-.041.019a.535.535 0 01-.122.036h.005a.346.346 0 01-.031.003l.01-.001-.013.001c-.079.005-.145-.021-.19-.095a.113.113 0 01-.014-.065c.027-.465 2.034-1.991 2.152-2.642l.009-.048c.1-.65-.271-.817-.791-.493zM11.938 2.984c-4.798 0-8.688 3.829-8.688 8.55 0 .692.083 1.364.24 2.008l.008-.009c.252-.298.612-.46 1.017-.46.355.008.699.117.993.312.22.14.465.384.715.694.261-.372.69-.598 1.15-.605.852 0 1.367.728 1.562 1.383l.047.105.06.127c.192.396.595 1.139 1.143 1.68 1.06 1.04 1.324 2.115.8 3.266a8.865 8.865 0 002.024-.014c-.505-1.12-.26-2.17.74-3.186l.066-.066c.695-.684 1.157-1.69 1.252-1.912.195-.655.708-1.383 1.56-1.383.46.007.889.233 1.15.605.25-.31.495-.553.718-.694a1.87 1.87 0 01.99-.312c.357 0 .682.126.925.36.14-.61.215-1.245.215-1.898 0-4.722-3.89-8.55-8.687-8.55zm1.857 8.926l.439-.212c.553-.264.89-.383.89.152 0 1.093-.771 3.208-3.155 3.262h-.184c-2.325-.052-3.116-2.06-3.156-3.175l-.001-.087c0-1.107 1.452.586 3.25.586.716 0 1.379-.272 1.917-.526zm4.017-3.143c.45 0 .813.358.813.8 0 .441-.364.8-.813.8a.806.806 0 01-.812-.8c0-.442.364-.8.812-.8zm-11.624 0c.448 0 .812.358.812.8 0 .441-.364.8-.812.8a.806.806 0 01-.813-.8c0-.442.364-.8.813-.8zm7.79-.841c.32-.384.846-.54 1.33-.394.483.146.83.564.878 1.06.048.495-.212.97-.659 1.203-.322.168-.447-.477-.767-.585l.002-.003c-.287-.098-.772.362-.925.079a1.215 1.215 0 01.14-1.36zm-4.323 0c.322.384.377.92.14 1.36-.152.283-.64-.177-.925-.079l.003.003c-.108.036-.194.134-.273.24l-.118.165c-.11.15-.22.262-.377.18a1.226 1.226 0 01-.658-1.204c.048-.495.395-.913.878-1.059a1.262 1.262 0 011.33.394z"],
    vercel: ["currentColor", "M12 0l12 20.785H0L12 0z"],
    nvidia: ["#74B71B", "M10.212 8.976V7.62c.127-.01.256-.017.388-.021 3.596-.117 5.957 3.184 5.957 3.184s-2.548 3.647-5.282 3.647a3.227 3.227 0 01-1.063-.175v-4.109c1.4.174 1.681.812 2.523 2.258l1.873-1.627a4.905 4.905 0 00-3.67-1.846 6.594 6.594 0 00-.729.044m0-4.476v2.025c.13-.01.259-.019.388-.024 5.002-.174 8.261 4.226 8.261 4.226s-3.743 4.69-7.643 4.69c-.338 0-.675-.031-1.007-.092v1.25c.278.038.558.057.838.057 3.629 0 6.253-1.91 8.794-4.169.421.347 2.146 1.193 2.501 1.564-2.416 2.083-8.048 3.763-11.24 3.763-.308 0-.603-.02-.894-.048V19.5H24v-15H10.21zm0 9.756v1.068c-3.356-.616-4.287-4.21-4.287-4.21a7.173 7.173 0 014.287-2.138v1.172h-.005a3.182 3.182 0 00-2.502 1.178s.615 2.276 2.507 2.931m-5.961-3.3c1.436-1.935 3.604-3.148 5.961-3.336V6.523C5.81 6.887 2 10.723 2 10.723s2.158 6.427 8.21 7.015v-1.166C5.77 16 4.25 10.958 4.25 10.958h-.002z"],
    typesafe: ["currentColor", "M11.96 0L16.49 2.89L16.49 7.11L20.22 9.47L20.22 18.67L12.04 24L7.51 21.11L7.51 16.8L3.78 14.4L3.78 5.33ZM11.16 2.4L5.33 6.18L5.33 12.53L7.51 11.16L7.51 7.07L11.24 4.62ZM12.84 2.4L12.8 4.67L14.93 6.04L14.98 3.78ZM12 6L9.73 7.47L11.96 8.98L14.27 7.51ZM9.11 8.93L9.07 11.16L11.24 12.53L11.24 10.36ZM14.93 8.93L12.8 10.31L12.8 14.4L9.07 16.8L9.07 19.2L14.98 15.38ZM16.58 8.93L16.49 15.38L18.67 16.76L18.67 10.31ZM8.27 12.49L6 13.96L8.22 15.47L10.58 14ZM15.69 16.76L9.73 20.67L12.04 22.13L17.96 18.27Z"],
  };
  const logoSvg = (key) => LOGOS[key] ? `<svg class="logo" width="14" height="14" viewBox="0 0 24 24" aria-hidden="true"><path fill="${LOGOS[key][0]}" d="${LOGOS[key][1]}"/></svg>` : "";
  // The Antigravity CLI's models, whatever their name (Iconoir terminal; rings.rs ANTIGRAVITY_ICON)
  const terminalIcon = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M 13 17 H 20 M 5 7 L 10 12 L 5 17"/></svg>';
  const clipIcon = '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M 21.438 11.662 L 12.248 20.852 C 11.123 21.978 9.596 22.611 8.003 22.611 C 6.411 22.611 4.884 21.978 3.758 20.852 C 2.632 19.726 2 18.199 2 16.607 C 2 15.015 2.632 13.488 3.758 12.362 L 12.948 3.172 C 13.699 2.422 14.717 2 15.778 2 C 16.84 2 17.858 2.422 18.608 3.172 C 19.359 3.923 19.781 4.941 19.781 6.002 C 19.781 7.064 19.359 8.082 18.608 8.832 L 9.408 18.022 C 9.033 18.398 8.524 18.608 7.993 18.608 C 7.463 18.608 6.954 18.398 6.578 18.022 C 6.203 17.647 5.992 17.138 5.992 16.607 C 5.992 16.076 6.203 15.568 6.578 15.192 L 15.068 6.712"/></svg>';
  const sendIcon = '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M 12 21 L 12 3 M 12 3 L 20.5 11.5 M 12 3 L 3.5 11.5"/></svg>';
  const stopIcon = '<svg width="7" height="7" viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"><path d="M 21 3.6 V 20.4 C 21 20.731 20.731 21 20.4 21 H 3.6 C 3.269 21 3 20.731 3 20.4 V 3.6 C 3 3.269 3.269 3 3.6 3 H 20.4 C 20.731 3 21 3.269 21 3.6 Z"/></svg>';
  const xIcon = '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M 6.758 17.243 L 12.001 12 M 17.244 6.757 L 12.001 12 M 12.001 12 L 6.758 6.757 M 12.001 12 L 17.244 17.243"/></svg>';
  // The mic (Iconoir microphone; -warning: not enough memory; -mute: blocked in Windows)
  const MIC = {
    "": "M 12 2 L 12 2 A 3 3 0 0 1 15 5 L 15 11 A 3 3 0 0 1 12 14 L 12 14 A 3 3 0 0 1 9 11 L 9 5 A 3 3 0 0 1 12 2 Z M 5 10 V 11 C 5 14.866 8.134 18 12 18 V 18 V 18 C 15.866 18 19 14.866 19 11 V 10 M 12 18 V 22 M 12 22 H 9 M 12 22 H 15",
    "no-memory": "M 21 14 L 21 18 M 21 22.01 L 21.01 21.999 M 10 2 L 10 2 A 3 3 0 0 1 13 5 L 13 11 A 3 3 0 0 1 10 14 L 10 14 A 3 3 0 0 1 7 11 L 7 5 A 3 3 0 0 1 10 2 Z M 3 10 V 11 C 3 14.866 6.134 18 10 18 V 18 V 18 C 13.866 18 17 14.866 17 11 V 10 M 10 18 V 22 M 10 22 H 7 M 10 22 H 13",
    "mic-blocked": "M 3 3 L 21 21 M 9 9 V 9 C 9 11.761 11.239 14 14 14 V 14 M 15 10.5 V 5 C 15 3.343 13.657 2 12 2 V 2 C 10.343 2 9 3.343 9 5 V 5.5 M 5 10 V 11 C 5 14.866 8.134 18 12 18 V 18 V 18 C 15.866 18 19 14.866 19 11 V 10 M 12 18 V 22 M 12 22 H 9 M 12 22 H 15",
  };
  const failIcon = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4l9 16H3zM12 10v4.5M12 17.5h.01"/></svg>';
  const micIcon = (err) => `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="${MIC[err] || MIC[""]}"/></svg>`;
  const downIcon = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M 12 3 L 12 21 M 12 21 L 20.5 12.5 M 12 21 L 3.5 12.5"/></svg>';
  const copyText = async (text) => {
    try { await navigator.clipboard.writeText(text); return true; }
    catch {
      const ta = Object.assign(document.createElement("textarea"), { value: text });
      document.body.appendChild(ta);
      ta.select();
      const ok = document.execCommand("copy");
      ta.remove();
      return ok;
    }
  };

  // "?shown": a page opened from inside the panel shows at once instead of waiting for Rondell's reveal
  const panelMode = location.hostname === "qs.localhost" && !!window.ipc;
  const post = (m) => { if (panelMode) window.ipc.postMessage(m); };
  const pageName = decodeURIComponent(location.pathname.split("/").pop());
  // The height the page last asked the panel for; while a turn streams it never asks for less than it had (floor), so a
  // block that re-parses can't make the panel bob. over: when it first asked for more than its window since the window
  // last changed; maxed: the panel didn't grow to that (screen height, or a height the reader dragged); revealing:
  // until when what's new is still being uncovered.
  const fit = { streaming: false, floor: 0, asked: 0, over: 0, maxed: false, revealing: 0, ask: () => {} };
  if (panelMode) {
    root.classList.add("panel");
    if (new URLSearchParams(location.search).has("shown")) root.classList.add("shown");
    // Escape closes the panel, but not over a draft in the composer (typed, still being composed, or files)
    document.addEventListener("keydown", (e) => {
      if (e.key !== "Escape" || e.isComposing) return;
      // The mic's menu closes, then listening stops, before the panel does
      if (vmenu) return closeVoiceMenu(true);
      if (voice.state === "on") return voiceStop();
      const input = e.target.closest && e.target.closest(".composer textarea");
      if (!input || (!input.value.trim() && !attached.length)) post("close");
    });
    // A file dropped anywhere but the composer goes nowhere (WebView2 would open it in the panel)
    addEventListener("dragover", (e) => {
      e.preventDefault();
      e.dataTransfer.dropEffect = e.target.closest && e.target.closest(".composer") ? "copy" : "none";
    });
    addEventListener("drop", (e) => e.preventDefault());
    // Clicked in: from now on a click outside the panel closes it (panel.closeOnClickOutside, answer.rs)
    document.addEventListener("pointerdown", () => post("engaged"), true);
    // minheight is in % of the screen height
    post("minheight:" + (data.kind === "index" ? 50 : 0));
    // Rondell sizes the panel to the content (screen height at most) and calls qsPanelShow once it opens
    fit.ask = () => {
      let h = Math.ceil(document.body.getBoundingClientRect().height);
      if (fit.streaming) h = fit.floor = Math.max(h, fit.floor);
      if (h === fit.asked) return;
      fit.asked = h;
      if (h > innerHeight && !fit.over) fit.over = performance.now();
      post("height:" + h);
    };
    new ResizeObserver(() => fit.ask()).observe(document.body);
    window.qsPanelShow = () => setTimeout(() => root.classList.add("shown"), 120);
    // The page window takes a new height at once while the glass under it grows over 420 ms (answer.rs page_height,
    // comp.rs grow): what's new at the bottom is uncovered in step with the glass (body's clip-path transition, the
    // same curve), so nothing shows past it. Not while an edge is dragged (the glass follows the mouse then), nor with
    // reduced motion (the glass takes its size at once: pure.rs panel_grow_ms).
    let seen = innerHeight, dragging = false, unclip = 0;
    addEventListener("resize", () => {
      const h = innerHeight, body = document.body;
      Object.assign(fit, { over: 0, maxed: false });
      if (h > seen && !dragging && !still.matches) {
        const line = (y) => `inset(0 0 calc(100% - ${Math.round(scrollY + y)}px) 0)`;
        if (!body.style.clipPath) {   // a reveal under way goes on from where it is, like the glass
          body.style.transitionDuration = "0s";
          body.style.clipPath = line(seen);
          getComputedStyle(body).clipPath;
          body.style.transitionDuration = "";
        }
        body.style.clipPath = line(h);
        fit.revealing = performance.now() + 420;
        clearTimeout(unclip);
        unclip = setTimeout(() => { body.style.clipPath = ""; }, 480);
      }
      seen = h;
    });
    document.body.insertAdjacentHTML("beforeend", ["l", "r", "b", "bl", "br"].map((e) => `<div class="grip ${e}" data-edge="${e}"></div>`).join(""));
    document.querySelectorAll(".grip").forEach((grip) => grip.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      grip.setPointerCapture(e.pointerId);
      const x0 = e.screenX, y0 = e.screenY;
      let frame = 0, last = null;
      dragging = true;
      post("resize:start");
      const move = (ev) => {
        last = ev;
        frame = frame || requestAnimationFrame(() => {
          frame = 0;
          post(`resize:${grip.dataset.edge}:${last.screenX - x0}:${last.screenY - y0}`);
        });
      };
      const up = () => {
        grip.removeEventListener("pointermove", move);
        grip.removeEventListener("lostpointercapture", up);
        cancelAnimationFrame(frame);
        if (last) post(`resize:${grip.dataset.edge}:${last.screenX - x0}:${last.screenY - y0}`);
        post("resize:end");
        dragging = false;
      };
      grip.addEventListener("pointermove", move);
      grip.addEventListener("lostpointercapture", up);
    }));
    post("title:" + title);   // the header's title (answer.rs)
    // The page's own links (history entries, past answers) stay in the panel; a link inside an answer never does
    document.addEventListener("click", (e) => {
      const a = e.target.closest("a[href]");
      if (a && a.closest(".answer")) { if (!isLink(a.getAttribute("href"))) e.preventDefault(); return; }
      if (a && /^[^:?#]+\.html$/i.test(a.getAttribute("href"))) {
        e.preventDefault();
        location.href = a.href.split(/[?#]/)[0] + "?shown";
      }
    });
  }
  // A site's icon: its favicon from Google's favicon service (the only request outside qs.localhost the page makes on its own) over its
  // first letter, which shows when the favicon can't be loaded (the image removes itself). Source icons off
  // (panel.favicons, data-favicons="off"): the letter alone, no image, so no request
  const favUrl = (host) => "https://www.google.com/s2/favicons?domain=" + encodeURIComponent(host || "") + "&sz=64";
  const fav = (host) => letter(host) + (root.dataset.favicons === "off" ? "" :
    `<img class="fav" src="${esc(favUrl(host))}" alt="" referrerpolicy="no-referrer">`);
  document.addEventListener("error", (e) => { if (e.target.classList && e.target.classList.contains("fav")) e.target.remove(); }, true);
  const srcLink = (s) => `<a class="src" href="${esc(safeUrl(s.url))}" target="_blank" rel="noopener noreferrer">` +
    `<span class="av" aria-hidden="true">${fav(s.host)}</span>` +
    `<span class="title">${esc(s.title)}</span><span class="host">${esc(s.host)}</span></a>`;

  if (data.kind === "index") return historyPage();

  // --- Markdown -------------------------------------------------------------------------------------------------
  // Citations travel through Markdown and sanitizing as inert private-use tokens (removed from the model's own text
  // first), then become chips built as DOM nodes in text nodes only: nothing is spliced into the sanitized HTML. A part
  // holding a file the model made (m: {mime, data}, e.g. Gemini's images) travels the same way.
  const OPEN = "\uE000", CLOSE = "\uE001", MEDIA = "\uE002", MEND = "\uE003", TOKENS = /[\uE000-\uE003]/g;
  // No srcset, inline style or background attribute (any can fetch an address); no other media. data: links stay, to
  // become Save chips.
  const PURIFY = { FORBID_TAGS: ["form", "input", "button", "textarea", "select", "style", "picture", "source", "video", "audio", "image"],
    FORBID_ATTR: ["formaction", "srcset", "style", "background", "poster"], ADD_DATA_URI_TAGS: ["a"] };
  const imageIcon = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M 21 3.6 V 20.4 C 21 20.731 20.731 21 20.4 21 H 3.6 C 3.269 21 3 20.731 3 20.4 V 3.6 C 3 3.269 3.269 3 3.6 3 H 20.4 C 20.731 3 21 3.269 21 3.6 Z M 3 16 L 10 13 L 21 18 M 16 10 C 14.895 10 14 9.105 14 8 C 14 6.895 14.895 6 16 6 C 17.105 6 18 6.895 18 8 C 18 9.105 17.105 10 16 10 Z"/></svg>';
  const fileIcon = '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M 6 20 L 18 20 M 12 4 V 16 M 12 16 L 15.5 12.5 M 12 16 L 8.5 12.5"/></svg>';
  const playIcon = '<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"><path d="M 6.906 4.537 C 6.506 4.3 6 4.588 6 5.053 V 18.947 C 6 19.412 6.506 19.7 6.906 19.463 L 18.629 12.516 C 19.021 12.284 19.021 11.716 18.629 11.484 L 6.906 4.537 Z"/></svg>';
  const audioIcon = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M 20 14 V 3 L 9 5 V 16 M 17 19 H 18 C 19.105 19 20 18.105 20 17 V 14 H 17 C 15.895 14 15 14.895 15 16 V 17 C 15 18.105 15.895 19 17 19 Z M 6 21 H 7 C 8.105 21 9 20.105 9 19 V 16 H 6 C 4.895 16 4 16.895 4 18 V 19 C 4 20.105 4.895 21 6 21 Z"/></svg>';
  const openIcon = '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M 21 3 L 15 3 M 21 3 L 12 12 M 21 3 V 9 M 21 13 V 19 C 21 20.105 20.105 21 19 21 H 5 C 3.895 21 3 20.105 3 19 V 5 C 3 3.895 3.895 3 5 3 H 11"/></svg>';
  const hostOf = (u) => { try { return new URL(u).hostname; } catch { return ""; } };
  const fmtSize = (n) => (n < 1024 ? `${n} B` : n < 1048576 ? `${(n / 1024).toFixed(n < 10240 ? 1 : 0)} KB` : `${(n / 1048576).toFixed(1)} MB`);

  // Nothing in an answer loads from the web until it is clicked: an address could carry data out (the selection, say).
  // A web image is a box with its alt text and host; clicked, it loads (and stays loaded when the turn re-renders), and
  // a click on it then opens it in the browser. Embedded data: images show at once and open larger. Done on the
  // sanitized fragment, which is inert until it is inserted.
  const IMG_DATA = /^data:image\/(png|jpe?g|gif|webp|avif);/i;
  // new Image() runs inside libraries (mermaid's image shape loads its address while it lays out): only data: loads
  const srcProp = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, "src");
  window.Image = function Image(w, h) {
    const img = document.createElement("img");
    if (w !== undefined) img.width = w;
    if (h !== undefined) img.height = h;
    return Object.defineProperty(img, "src", { get: () => srcProp.get.call(img), set: (v) => { if (IMG_DATA.test(String(v))) srcProp.set.call(img, v); } });
  };
  const loaded = new Set();   // web image addresses clicked to load
  const imageBox = (src, alt) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "img-ph";
    b.dataset.src = src;   // an attribute nothing loads
    b.dataset.alt = alt;
    b.title = src;
    b.innerHTML = `${imageIcon}<span class="ph-alt"></span><span class="ph-host"></span>`;
    b.querySelector(".ph-alt").textContent = alt || "Image";
    b.querySelector(".ph-host").textContent = hostOf(src);
    return b;
  };
  const webImage = (src, alt) => {
    const a = Object.assign(document.createElement("a"), { className: "img-link", href: src, target: "_blank", rel: "noopener noreferrer", title: src });
    a.appendChild(Object.assign(document.createElement("img"), { src, alt, referrerPolicy: "no-referrer" }));
    return a;
  };
  function defuse(frag) {
    frag.querySelectorAll("img").forEach((img) => {
      const src = (img.getAttribute("src") || "").trim(), alt = (img.getAttribute("alt") || "").trim();
      if (IMG_DATA.test(src)) { img.classList.add("data-img"); return; }
      if (/^https:\/\//i.test(src)) { img.replaceWith(loaded.has(src) ? webImage(src, alt) : imageBox(src, alt)); return; }
      // Anything else can't load here (http: isn't allowed): a chip, a link to the browser for a web address
      const rep = document.createElement(isLink(src) && !/^mailto:/i.test(src) ? "a" : "span");
      rep.className = "img-ph";
      if (rep.tagName === "A") Object.assign(rep, { href: src, target: "_blank", rel: "noopener noreferrer", title: src });
      rep.textContent = [alt || "Image", rep.tagName === "A" ? hostOf(src) : ""].filter(Boolean).join(" · ");
      img.replaceWith(rep);
    });
    // Inline SVG may only point inside itself (no external use/href, no url() to another document); a CSS escape could
    // spell url( and image-set( loads too
    frag.querySelectorAll("svg, svg *").forEach((el) => [...el.attributes].forEach((a) => {
      if ((/href$/i.test(a.name) && !a.value.trim().startsWith("#")) || /url\s*\(\s*['"]?\s*(?!#)|\\|image-set\s*\(/i.test(a.value)) el.removeAttribute(a.name);
    }));
    // A file written into a link (data:…): a chip that saves it
    frag.querySelectorAll("a[href]").forEach((a) => {
      if (/^\s*data:/i.test(a.getAttribute("href"))) a.replaceWith(fileChip(a.textContent.trim(), a.getAttribute("href").trim()));
    });
  }

  // A file in an answer: "data:<mime>[;base64],<payload>" (a link the model wrote, or one of its parts)
  const EXT = { "text/plain": "txt", "text/csv": "csv", "text/html": "html", "text/markdown": "md", "application/json": "json", "application/pdf": "pdf",
    "application/xml": "xml", "text/xml": "xml", "application/zip": "zip", "image/jpeg": "jpg", "image/svg+xml": "svg", "audio/mpeg": "mp3", "audio/x-wav": "wav" };
  const b64 = (bytes) => {
    let s = "";
    for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
    return btoa(s);
  };
  const b64Text = (text) => b64(new TextEncoder().encode(text));
  const parseData = (url) => {
    const m = /^data:([^,;]*)((?:;[^,;]*)*?)(;base64)?,([\s\S]*)$/i.exec(url);
    if (!m) return null;
    let data = m[4];
    try { data = m[3] ? decodeURIComponent(data).replace(/\s+/g, "") : b64Text(decodeURIComponent(data)); } catch { return null; }
    if (!/^[A-Za-z0-9+/_-]*=*$/.test(data)) return null;
    return { mime: (m[1] || "text/plain").toLowerCase(), data, size: Math.max(0, Math.floor(data.length * 3 / 4) - /=*$/.exec(data)[0].length) };
  };
  const fileName = (text, mime) => {
    if (/^[^\s/\\]{1,80}\.[A-Za-z0-9]{1,8}$/.test(text)) return text;
    const sub = (mime.split("/")[1] || "").replace(/^x-/, "");
    return "file." + (EXT[mime] || (/^[a-z0-9]{1,8}$/.test(sub) ? sub : "bin"));
  };
  function fileChip(text, url) {
    const d = parseData(url), chip = document.createElement(d ? "button" : "span");
    chip.className = "file-chip";
    chip.innerHTML = `${fileIcon}<span class="fc-name"></span><span class="fc-size"></span>`;
    chip.querySelector(".fc-name").textContent = d ? fileName(text, d.mime) : text || "File";
    chip.querySelector(".fc-size").textContent = d ? fmtSize(d.size) : "";
    if (d) Object.assign(chip, { type: "button", title: "Save", file: { name: fileName(text, d.mime), data: d.data } });
    return chip;
  }
  // Saving goes to Rondell (a Save dialog: answer.rs, saveas.rs); in a browser the browser downloads it
  function saveFile(name, data) {
    if (panelMode) return post("save:" + JSON.stringify({ name, data }));
    Object.assign(document.createElement("a"), { download: name, href: "data:application/octet-stream;base64," + data }).click();
  }

  // A picture the model made, with Copy (Rondell puts it on the clipboard) and Save under it
  function madePicture(name, url, d) {
    const pic = document.createElement("div");
    pic.className = "media-pic";
    pic.appendChild(Object.assign(document.createElement("img"), { className: "data-img", alt: name || "Generated image", src: url }));
    const acts = pic.appendChild(document.createElement("div"));
    acts.className = "media-acts";
    acts.innerHTML = (panelMode ? `<button type="button" class="icon-btn pic-copy" aria-label="Copy picture" title="Copy picture">${copyIcon}</button>` : "") +
      `<button type="button" class="icon-btn pic-save" aria-label="Save picture" title="Save picture">${fileIcon}</button>`;
    const file = { name: fileName(name, d.mime).replace(/^file/, "image"), data: d.data };
    acts.querySelectorAll("button").forEach((b) => { b.file = file; });
    return pic;
  }

  // What the page plays by itself: from a blob: URL (loads nothing from the web, N44), one per file so that a re-render
  // doesn't reload its player
  const PLAYS = /^(audio\/(mpeg|mp3|wav|x-wav|wave|ogg|mp4|m4a|flac|aac)|video\/(mp4|webm))$/;
  const blobUrls = new Map();
  function blobUrl(mime, data) {
    if (!blobUrls.has(data)) {
      let bin = "";
      try { bin = atob(data); } catch { return ""; }
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      blobUrls.set(data, URL.createObjectURL(new Blob([bytes], { type: mime })));
    }
    return blobUrls.get(data);
  }

  // A file the model made that isn't a picture in the page: its player, or without its bytes a card with its name and size;
  // under it Copy, Save and Open, which Rondell does by the file's plain name beside the page (`made`); a browser has no
  // Rondell: Save, from the page's own bytes
  function madeFile(media, name) {
    const mime = String(media.mime || ""), src = media.data && PLAYS.test(mime) ? blobUrl(mime, String(media.data)) : "";
    const what = mime.startsWith("video/") ? "video" : mime.startsWith("audio/") ? "sound" : mime.startsWith("image/") ? "picture" : "file";
    const box = document.createElement("div");
    box.className = "media-made";
    if (src) box.appendChild(Object.assign(document.createElement(mime.split("/")[0]), { controls: true, src }));
    else {
      const card = box.appendChild(document.createElement("div"));
      card.className = "media-card";
      card.innerHTML = `<span class="mc-info"><span class="mc-icon">${what === "video" ? playIcon : what === "sound" ? audioIcon : fileIcon}</span>` +
        `<span class="mc-text"><span class="mc-title"></span><span class="mc-host"></span></span></span>`;
      card.querySelector(".mc-title").textContent = name || "File";
      card.querySelector(".mc-host").textContent = fmtSize(+media.size || 0);
    }
    const onFile = panelMode && media.made, button = (act, label, icon) => `<button type="button" class="icon-btn made-act" data-act="${act}" aria-label="${label} ${what}" title="${label} ${what}">${icon}</button>`;
    const acts = box.appendChild(document.createElement("div"));
    acts.className = "media-acts";
    acts.innerHTML = (onFile ? button("copy", "Copy", copyIcon) : "") + (onFile || media.data ? button("save", "Save", fileIcon) : "") + (onFile ? button("open", "Open", openIcon) : "");
    const file = { name: fileName(name, mime), data: String(media.data || ""), made: onFile ? String(media.made) : "" };
    acts.querySelectorAll("button").forEach((b) => { b.file = file; });
    return box;
  }

  // A file the model made (a part with m): an image shows at once, a sound or video plays, one kept beside the page is a
  // card, anything else a Save chip, one too large for a page saved before those a chip with its size; alone in its paragraph
  // it takes the paragraph's place
  function placeMedia(frag, parts) {
    const walker = document.createTreeWalker(frag, NodeFilter.SHOW_TEXT), hits = [];
    while (walker.nextNode()) if (walker.currentNode.nodeValue.includes(MEDIA)) hits.push(walker.currentNode);
    for (const node of hits) {
      const block = node.parentElement, out = document.createDocumentFragment();
      node.nodeValue.split(/(\uE002\d+\uE003)/).forEach((piece) => {
        const m = /^\uE002(\d+)\uE003$/.exec(piece), media = m && parts[+m[1]] && parts[+m[1]].m;
        if (!m) { if (piece) out.appendChild(document.createTextNode(piece.replace(/[\uE002\uE003]/g, ""))); return; }
        if (!media || block.closest("pre, code")) return;
        const name = String(media.name || "");
        if (media.made || (media.data && PLAYS.test(String(media.mime || "")))) {
          out.appendChild(madeFile(media, name));
          return;
        }
        if (!media.data) {
          const chip = out.appendChild(fileChip(name, ""));
          chip.querySelector(".fc-size").textContent = fmtSize(+media.size || 0);
          return;
        }
        const url = `data:${String(media.mime || "")};base64,${String(media.data)}`, d = IMG_DATA.test(url) && parseData(url);
        out.appendChild(d ? madePicture(name, url, d) : fileChip(name, url));
      });
      node.replaceWith(out);
      if (block.tagName === "P" && block.childNodes.length === 1 && block.firstChild.nodeType === 1) block.replaceWith(block.firstChild);
    }
  }

  // TeX ($…$, $$…$$, \(…\), \[…\]: the marked extensions below) is drawn by KaTeX (lib/katex.min.js, loaded when an
  // answer first has some). Each formula's markup is kept, so re-rendering a streaming turn draws nothing twice.
  let katexReady = null;
  const texCache = new Map();
  const loadKatex = () => katexReady || (katexReady = new Promise((resolve, reject) => {
    document.head.appendChild(Object.assign(document.createElement("link"), { rel: "stylesheet", href: "../lib/katex.min.css" }));
    const s = document.createElement("script");
    s.src = "../lib/katex.min.js";
    s.onload = resolve;
    s.onerror = reject;
    document.head.appendChild(s);
  }));
  function renderMath(scope) {
    const list = scope.querySelectorAll(".math:not(.tex)");
    if (!list.length) return;
    if (!window.katex) { loadKatex().then(() => renderMath(app), () => {}); return; }
    list.forEach((el) => {
      const display = el.classList.contains("display"), key = (display ? "$$" : "$") + el.textContent;
      let html = texCache.get(key);
      if (html === undefined) {
        // trust: false: no \href, \url, \includegraphics or styles of the model's own
        try { html = katex.renderToString(el.textContent, { displayMode: display, throwOnError: false, trust: false, strict: "ignore" }); } catch { html = ""; }
        if (texCache.size > 500) texCache.clear();
        texCache.set(key, html);
      }
      if (html) { el.innerHTML = html; el.classList.add("tex"); }
    });
  }

  let markedReady = false;
  const setupMarked = () => {
    if (markedReady || !window.marked) return;
    markedReady = true;
    const tex = (text, display, tag) => `<${tag} class="math${display ? " display" : ""}">${esc(text.trim())}</${tag}>`;
    marked.use({
      gfm: true,
      // Task lists as plain marks (sanitizing removes <input>)
      renderer: { checkbox: (t) => `<span class="task${t.checked ? " done" : ""}"></span>` },
      extensions: [
        // $$…$$ and \[…\] on lines of their own
        { name: "mathBlock", level: "block",
          start: (src) => { const m = /^ {0,3}(\$\$|\\\[)/m.exec(src); return m ? m.index : undefined; },
          tokenizer: (src) => {
            const m = /^ {0,3}\$\$([\s\S]+?)\$\$[ \t]*(?:\n+|$)/.exec(src) || /^ {0,3}\\\[([\s\S]+?)\\\][ \t]*(?:\n+|$)/.exec(src);
            if (m) return { type: "mathBlock", raw: m[0], text: m[1] };
          },
          renderer: (t) => tex(t.text, true, "div") },
        // In a line: \(…\), \[…\], $$…$$, and $…$ only when it can't be money: no space inside either $, and no digit
        // right after the closing one ("$5 and $10" stays text); never across a backtick, so a code span stays code.
        { name: "math", level: "inline",
          start: (src) => { const m = /\$|\\\(|\\\[/.exec(src); return m ? m.index : undefined; },
          tokenizer: (src) => {
            let m = /^\\\(([\s\S]+?)\\\)/.exec(src);
            if (m) return { type: "math", raw: m[0], text: m[1], display: false };
            m = /^\\\[([\s\S]+?)\\\]/.exec(src) || /^\$\$([^$]+?)\$\$/.exec(src);
            if (m) return { type: "math", raw: m[0], text: m[1], display: true };
            m = /^\$(?![\s$])((?:\\\$|[^$\n`])+?)(?<![\s\\])\$(?!\d)/.exec(src);
            if (m) return { type: "math", raw: m[0], text: m[1], display: false };
          },
          renderer: (t) => tex(t.text, t.display, "span") },
        // Footnotes: "[^1]" marks and "[^1]: note" lines (marked alone takes those for link definitions and drops them)
        { name: "footnote", level: "block",
          start: (src) => { const m = /^\[\^[^\]\s]+\]:/m.exec(src); return m ? m.index : undefined; },
          tokenizer(src) {
            const m = /^\[\^([^\]\s]{1,40})\]:[ \t]*([^\n]*(?:\n(?: {2,}|\t)[^\n]*)*)(?:\n+|$)/.exec(src);
            if (m) return { type: "footnote", raw: m[0], id: m[1], tokens: this.lexer.inlineTokens(m[2].replace(/\n\s+/g, " ")) };
          },
          renderer(t) { return `<div class="footnote" data-fn="${esc(t.id)}"><span class="fn-label">${esc(t.id)}</span> ${this.parser.parseInline(t.tokens)}</div>`; } },
        { name: "footnoteRef", level: "inline",
          start: (src) => { const i = src.indexOf("[^"); return i < 0 ? undefined : i; },
          tokenizer: (src) => { const m = /^\[\^([^\]\s]{1,40})\]/.exec(src); if (m) return { type: "footnoteRef", raw: m[0], id: m[1] }; },
          renderer: (t) => `<sup class="fn-ref" data-fn="${esc(t.id)}">${esc(t.id)}</sup>` },
      ],
    });
  };
  // A part's chips go before its trailing line breaks, so the next part's block (a list, a code fence) still starts a line.
  // Line ends become \n as marked makes them, so a streamed block's raw has the length of its text (streamBlocks)
  const partMd = (p, i) => {
    if (p.m) return "\n\n" + MEDIA + i + MEND + "\n\n";
    const t = String(p.t || "").replace(TOKENS, "").replace(/\r\n?/g, "\n");
    if (!p.c || !p.c.length) return t;
    const m = /[ \t\n]*$/.exec(t);   // what marked takes for blank (not \s: a no-break space is text to it)
    return t.slice(0, m.index) + OPEN + p.c.join(",") + CLOSE + m[0];
  };
  const mdOf = (parts) => (parts || []).map(partMd).join("");
  function renderMarkdown(el, parts, sources) {
    setupMarked();
    const md = mdOf(parts);
    if (window.marked && window.DOMPurify) {
      const frag = DOMPurify.sanitize(marked.parse(md), { ...PURIFY, RETURN_DOM_FRAGMENT: true });
      defuse(frag);
      // Each block takes its own text's direction (an Arabic or Hebrew paragraph reads right to left); code stays as is
      frag.querySelectorAll("p, li, h1, h2, h3, h4, h5, h6, blockquote, th, td, summary").forEach((e) => e.setAttribute("dir", "auto"));
      placeMedia(frag, parts || []);
      renderMath(frag);
      el.replaceChildren(frag);
    } else {   // libraries missing: plain text
      el.innerHTML = "";
      const p = document.createElement("p");
      p.style.whiteSpace = "pre-wrap";
      p.textContent = md.replace(/\uE000[\d,]*\uE001|\uE002\d+\uE003/g, "");
      el.appendChild(p);
    }
    citeChips(el, sources || []);
  }
  function citeChips(el, sources) {
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    const hits = [];
    while (walker.nextNode()) if (/[\uE000\uE001]/.test(walker.currentNode.nodeValue)) hits.push(walker.currentNode);
    for (const node of hits) {
      const inCode = node.parentElement && node.parentElement.closest("code, pre");
      const frag = document.createDocumentFragment();
      node.nodeValue.split(/(\uE000[\d,]*\uE001)/).forEach((piece) => {
        const m = /^\uE000([\d,]*)\uE001$/.exec(piece);
        if (!m) { if (piece) frag.appendChild(document.createTextNode(piece.replace(TOKENS, ""))); return; }
        if (inCode) return;
        m[1].split(",").forEach((i) => {
          const s = sources[+i];
          if (!s || i === "") return;
          const a = document.createElement("a");
          a.className = "cite";
          a.href = safeUrl(s.url);
          a.target = "_blank";
          a.rel = "noopener noreferrer";
          a.title = s.title || "";
          a.textContent = siteName(s.host);
          frag.appendChild(a);
        });
      });
      node.replaceWith(frag);
    }
  }

  // --- Turns ------------------------------------------------------------------------------------------------------
  // data: the page's turns; the first answer is data itself, follow-ups data.followups. Each turn has a nonce (pages
  // from before nonces get one here); pushes and the file are matched to turns by it, never by position.
  const question = data.question || "Explain the selected text";
  document.title = question.length > 70 ? question.slice(0, 67) + "…" : question;
  let current = data;
  const nonceOf = (t) => t.nonce || (t.nonce = "old" + Math.random().toString(36).slice(2));
  nonceOf(current);
  (current.followups || []).forEach(nonceOf);
  const isPending = (t) => t === current ? current.kind === "pending" : !!t.pending;
  const turnFor = (nonce) => (current.nonce === nonce ? current : (current.followups || []).find((t) => t.nonce === nonce));
  const live = new Map();   // nonce -> {parts, sources, queries, phase, query, note, heard, deadline}
  let running = "";          // the nonce this page is waiting for
  let failNote = "", draft = "", diagrams = 0, mermaidReady = null;
  const copyable = new Map();   // nonce -> turn, for Copy

  // The question in a bubble (every turn alike) with its files under it. In a browser a top row gives the title and the
  // way to History, which the panel's header has.
  const filesHtml = (list) => (list && list.length ? `<div class="files">${list.map((f) => `<span>${clipIcon}${esc(f)}</span>`).join("")}</div>` : "");
  const head = () =>
    (panelMode ? "" : `<div class="eyebrow"><span class="badge">${esc(title)}</span><a href="index.html">History →</a></div>`) +
    `<div class="prompt-row"><div class="prompt" dir="auto">${esc(question)}</div>` + filesHtml(files) +
    (current.context ? `<details class="context"><summary>Selected text ›</summary><blockquote>${esc(current.context)}</blockquote></details>` : "") +
    `</div>`;

  // A long question shows its first 8 lines; Show more opens the rest (checked again when the width changes)
  function foldPrompts(scope) {
    scope.querySelectorAll(".prompt-row > .prompt").forEach((p) => {
      let btn = p.nextElementSibling && p.nextElementSibling.matches(".more-q") ? p.nextElementSibling : null;
      if (btn && btn.getAttribute("aria-expanded") === "true") return;
      p.classList.add("folded");
      const long = p.scrollHeight > p.clientHeight + 1;
      p.classList.toggle("folded", long);
      if (!long) { if (btn) btn.remove(); return; }
      if (btn) return;
      btn = Object.assign(document.createElement("button"), { type: "button", className: "more-q", textContent: "Show more" });
      btn.setAttribute("aria-expanded", "false");
      btn.addEventListener("click", () => {
        const open = p.classList.toggle("folded") === false;
        btn.textContent = open ? "Show less" : "Show more";
        btn.setAttribute("aria-expanded", String(open));
      });
      p.after(btn);
    });
  }
  let foldWidth = innerWidth;
  addEventListener("resize", () => { if (innerWidth !== foldWidth) { foldWidth = innerWidth; foldPrompts(app); } });

  // Did the provider answer with another model than asked? Only the turn can say (t.fallback); otherwise only Claude's
  // server-side fallback does that. OpenAI and Gemini report a dated or resolved id of the model asked for ("gpt-5-2026-…",
  // "gemini-pro-latest" → "gemini-3-pro-…"), which is not a fallback: there the ids are not compared at all.
  const isFallback = (t) => {
    const asked = current.requestedModel || "";
    if (!t.model || !asked) return false;
    if (typeof t.fallback === "boolean") return t.fallback;
    if (!/^claude/i.test(asked)) return false;
    return !(t.model.startsWith(asked) || asked.startsWith(t.model));
  };

  const isAgy = () => String(current.provider || "").toLowerCase() === "antigravity cli";
  // The model that answers: its provider's logo and the model's name (a fallback model by its id). A compatible
  // provider (Rondell's provider.rs COMPAT, by its name): the logo of the model's own name (a router's id names it last,
  // "anthropic/claude-…", as rings.rs model_icon), else the provider's. The Antigravity CLI's: terminalIcon
  const modelRow = (t) => {
    const id = t.model || current.requestedModel || "", own = id.split("/").pop();
    const prov = String(current.provider || "").toLowerCase();
    const agy = isAgy();
    const key = { claude: "claude", gemini: "gemini", openai: "openai" }[prov] ||
      (/^claude/.test(own) ? "claude" : /^gemini/.test(own) ? "gemini" : /^(gpt|o\d|chatgpt)/.test(own) ? "openai" : "") ||
      ({ "z.ai": "zai", "together ai": "together", "hugging face": "huggingface", "vercel ai gateway": "vercel" }[prov] || (LOGOS[prov] ? prov : ""));
    const fallback = isFallback(t);
    const name = fallback ? t.model : modelName || current.provider || "";
    return `<div class="model-row">${agy || key ? `<span class="av">${agy ? terminalIcon : logoSvg(key)}</span>` : ""}<span class="nm">${esc(name)}</span></div>`;
  };

  // The sources a turn searched: a few overlapping site icons and "N sources" (in the row under the answer, or the
  // status line while it runs), which opens the list of searches and results right after that row
  const usedQueries = (queriesIn) => (queriesIn || []).filter((q) => q.query || !q.error);   // drop malformed empty searches
  const sourcesBtn = (sources, queries, open) => {
    if (!usedQueries(queries).length && !sources.length) return "";
    const stack = [...new Set(sources.map((s) => s.host))].slice(0, 3).map((h) => `<i>${fav(h)}</i>`).join("");
    return `<button class="sources-btn" type="button" aria-expanded="${open ? "true" : "false"}">` +
      (stack ? `<span class="stack" aria-hidden="true">${stack}</span>` : "") +
      `${sources.length} ${sources.length === 1 ? "source" : "sources"}</button>`;
  };
  const sourcesPanel = (sources, queriesIn, open) => {
    const queries = usedQueries(queriesIn);
    if (!queries.length && !sources.length) return "";
    return `<div class="sources-panel"${open ? "" : " hidden"}>` + queries.map((q) =>
        `<div class="query"><div class="query-text">${searchIcon}<span>${esc(q.query)}</span></div>` +
        (q.error ? `<div class="results failed">Search failed (${esc(q.error)})</div>` :
          `<ul class="results">${(q.results || []).map((i) => sources[i] ? `<li>${srcLink(sources[i])}</li>` : "").join("")}</ul>`) +
        `</div>`).join("") +
      `</div>`;
  };

  // Short: time, tokens (a follow-up's cache reads) and cost (the model is named above the answer); the rest on hover
  const kTok = (n) => ((n || 0) / 1000).toFixed(1) + "k";
  const stats = (t, first) => {
    const u = t.usage || {}, fallback = isFallback(t);
    const model = fallback ? `${t.model} (fallback from ${current.requestedModel})` : current.requestedModel;
    // usd null: the model has no known price (shown as nothing, never $0)
    const secs = `${((t.elapsedMs || 0) / 1000).toFixed(1)} s`, cost = u.usd === null ? "" : `≈ ${usd(u.usd || 0)}`;
    const io = `${kTok(u.input)} in${u.cached ? ` (${kTok(u.cached)} cached)` : ""} / ${kTok(u.output)} out`;
    // (the Antigravity CLI gets no effort: its model ids name one)
    const full = [model, isAgy() ? "" : `effort ${current.effort}`, secs, io, `${u.searches || 0} ${u.searches === 1 ? "search" : "searches"}`, cost].filter(Boolean);
    // (a generating model says no tokens)
    const short = [secs, !first && u.cached ? `${kTok(u.cached)} cached` : u.input || u.output ? `${kTok(u.input)} in / ${kTok(u.output)} out` : "", cost];
    return `<span class="turn-meta" title="${esc(full.join(" · "))}">${esc(short.filter(Boolean).join(" · "))}</span>`;
  };

  const provider = () => current.provider || "The model";
  // (the Antigravity CLI's own errors begin with its name)
  const failure = (e) => (e.startsWith(provider()) ? e : `${provider()}: ${e}`);
  const isLast = (t) => { const f = current.followups || []; return f.length ? f[f.length - 1] === t : t === current; };

  // A finished turn (answer, error or both)
  function finalHtml(t, first) {
    let html = modelRow(t) + `<article class="answer"></article>`;
    // What the turn couldn't do on the way (a file a local model can't read, one the model made that couldn't be fetched)
    html += (t.notes || []).map((n) => `<div class="note">${esc(n)}</div>`).join("");
    // A quiet one: one muted line (answered without web search)
    html += (t.quiet || []).map((n) => `<div class="note quiet">${esc(n)}</div>`).join("");
    if (t.error) {
      const retry = panelMode && t.retry && isLast(t) && !running;
      html += `<div class="note">${t.error === "Stopped." ? "Stopped." : esc(failure(t.error))}` +
        (retry ? `<button type="button" class="icon-btn retry">Retry</button>` : "") + `</div>`;
    } else if (t.stop === "refusal")
      html += `<div class="note">${esc(provider())} declined to answer this${t.stopDetails && t.stopDetails.category ? ` (${esc(t.stopDetails.category)})` : ""}.</div>`;
    else if (t.stop === "max_tokens")
      html += `<div class="note">The answer was cut off at the length limit.</div>`;
    else if (t.stop === "pause_turn")
      html += `<div class="note">The search ran out of steps before finishing; this answer may be incomplete.</div>`;
    // A picture alone has no text to copy
    const hasText = (t.parts || []).some((p) => String(p.t || "").trim() !== "");
    const meta = t.usage && (t.elapsedMs || t.model) ? stats(t, first) : "";
    const src = sourcesBtn(t.sources || [], t.queries, false);
    if (hasText || meta || src)
      html += `<div class="actions">${hasText ? `<button type="button" class="icon-btn copy-answer">${copyIcon}<span>Copy</span></button>` : ""}` +
        `${src}${meta}</div>` +
        sourcesPanel(t.sources || [], t.queries, false);
    return html;
  }

  // A turn still running: what streamed so far, then its status with Stop
  function pendingHtml(t) {
    const L = live.get(t.nonce);
    const parts = L ? L.parts : [];
    const html = modelRow(t) +
      (parts.length ? `<article class="answer streaming" aria-busy="true"></article>` : "") +
      `<div class="pending"><span class="phase"></span>` +
      (L ? sourcesBtn(L.sources, L.queries, L.open) : "") +
      (panelMode && running === t.nonce ? `<button type="button" class="icon-btn stop">Stop</button>` : "") + `</div>` +
      (L ? sourcesPanel(L.sources, L.queries, L.open) : "");
    return html;
  }

  const bodyOf = (t) => app.querySelector(`[data-nonce="${CSS.escape(t.nonce)}"] > .body`);

  // Renders one turn's body; the others are left alone. keep: the streamed article of a turn just done, kept in place
  // (moving it would restart its blocks' fades) with the finished turn's rows around it
  function renderTurn(t, keep) {
    const body = bodyOf(t);
    if (!body) return;
    const first = t === current;
    if (isPending(t)) {
      body.innerHTML = pendingHtml(t);
      const L = live.get(t.nonce);
      const article = body.querySelector(".answer");
      if (article && L) paintLive(article, L);
      tickTurn(t);
      wireSources(body);
      const stop = body.querySelector(".stop");
      if (stop) stop.addEventListener("click", () => {
        post("stop:" + JSON.stringify({ file: pageName, nonce: t.nonce }));
        stop.disabled = true;
        stop.textContent = "Stopping…";
      });
      return;
    }
    if (keep && keep.parentElement === body) {
      const tmp = document.createElement("div");
      tmp.innerHTML = finalHtml(t, first);
      const spot = tmp.querySelector(".answer");
      [...body.childNodes].forEach((n) => { if (n !== keep) n.remove(); });
      while (tmp.firstChild !== spot) keep.before(tmp.firstChild);
      spot.remove();
      keep.after(...tmp.childNodes);
      keep.classList.remove("streaming");
      keep.removeAttribute("aria-busy");
      keep.querySelectorAll(":scope > .fresh, :scope > .table-wrap > .fresh").forEach((n) => { n.classList.remove("fresh"); n.style.animationDelay = ""; });
      delete keep.blocks;
    } else {
      body.innerHTML = finalHtml(t, first);
      const article = body.querySelector(".answer"), sources = t.sources || [];
      if (!openuiAnswer(article, mdOf(t.parts), true, sources, (text) => { renderMarkdown(article, partsOf(text, t.parts), sources); enhance(body, true); }))
        renderMarkdown(article, t.parts, sources);
    }
    copyable.set(t.nonce, t);
    enhance(body, true);
    const retry = body.querySelector(".retry");
    if (retry) retry.addEventListener("click", () => send(first ? question : t.question, t.nonce));
  }

  function turnSection(t) {
    const sec = document.createElement("section");
    sec.className = "turn";
    sec.dataset.nonce = t.nonce;
    sec.innerHTML = `<div class="prompt-row"><div class="prompt" dir="auto">${esc(t.question)}</div>${filesHtml(t.files)}</div><div class="body"></div>`;
    return sec;
  }

  // The whole page, once (and when a page without push gets its final data)
  function renderAll() {
    app.innerHTML = head() + `<div class="first" data-nonce="${esc(current.nonce)}"><div class="body"></div></div>`;
    renderTurn(current);
    (current.followups || []).forEach((t) => { app.appendChild(turnSection(t)); renderTurn(t); });
    renderComposer();
    foldPrompts(app);
  }

  // The follow-up composer: only in the panel, once the first answer can be followed up. While a turn runs it's
  // disabled and its button stops the turn. A problem (failNote) is a warning triangle beside the paperclip, its words
  // its tooltip and description, said once when it comes: never a line that pushes the composer up.
  function renderComposer() {
    let wrap = app.querySelector(".composer-wrap");
    const show = panelMode && current.kind === "answer" && current.followup;
    if (!show) { if (wrap) wrap.remove(); return; }
    if (!wrap) {
      wrap = document.createElement("div");
      wrap.className = "composer-wrap";
      wrap.innerHTML = `<form class="composer" autocomplete="off"><div class="attached" hidden></div><textarea rows="1" autocomplete="off" placeholder="Ask a follow-up…" aria-label="Follow-up question"></textarea>` +
        `<div class="vmirror" aria-hidden="true" hidden></div><span class="vwave" aria-hidden="true">${"<i></i>".repeat(WAVE)}</span>` +
        `<input type="file" multiple hidden><span id="fail-why" hidden></span><button type="button" class="fail" aria-label="Problem" aria-describedby="fail-why" hidden>${failIcon}</button>` +
        `<button type="button" class="attach" aria-label="Attach files" title="Attach files">${clipIcon}</button>` +
        `<button type="button" class="mic" aria-label="Talk" hidden>${micIcon("")}</button><button type="submit" class="send" aria-label="Send">${sendIcon}</button></form>`;
      const form = wrap.querySelector("form"), input = wrap.querySelector("textarea"), picker = wrap.querySelector("input[type=file]");
      // Typing while listening stops it; what's still being heard keeps its place. An edit into those words (or over
      // them) cancels instead: they stay as typed text and what comes after them is dropped
      input.addEventListener("beforeinput", () => {
        if (voice.writing || !voice.range) return;
        const s = input.selectionStart, e = input.selectionEnd, r = voice.range;
        if ((s < r.end && e > r.start) || (s > r.start && s < r.end)) { voiceCancel(); return fitComposer(); }
        voice.before = { len: input.value.length, s, e };
        if (voice.state === "on") voiceStop();
      });
      input.addEventListener("input", () => { if (!voice.writing) voiceEdited(input); draft = input.value; fitComposer(); });
      input.addEventListener("scroll", paintVoice, { passive: true });
      wireMic(wrap.querySelector(".send"));
      wireMic(wrap.querySelector(".mic"));
      input.addEventListener("keydown", (e) => {
        if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
          e.preventDefault();
          form.requestSubmit();
        }
      });
      form.addEventListener("submit", (e) => {
        e.preventDefault();
        if (running) {
          post("stop:" + JSON.stringify({ file: pageName, nonce: running }));
          return;
        }
        // Enter while listening sends what's there, the words still being heard too; the rest isn't waited for
        if (voice.state) { voiceCancel(); fitComposer(); }
        const text = input.value.trim();
        if (text || attached.length) send(text || "Explain the attached files", "", attached.splice(0));
      });
      // Files go with the next question: picked with the paperclip (WebView2's Open dialog), pasted (a screenshot, copied
      // files) or dropped on the composer
      wrap.querySelector(".attach").addEventListener("click", () => picker.click());
      picker.addEventListener("change", () => {
        const picked = [...picker.files];
        picker.value = "";   // the same file can be picked again
        if (picked.length) addFiles(picked).then(() => input.focus({ preventScroll: true }));
      });
      input.addEventListener("paste", (e) => {
        // Text that comes with a picture of itself (Office) pastes as text
        if (!e.clipboardData || !e.clipboardData.files.length || e.clipboardData.getData("text/plain")) return;
        e.preventDefault();
        addFiles(e.clipboardData.files);
      });
      form.addEventListener("dragenter", () => form.classList.add("drop"));
      form.addEventListener("dragleave", (e) => { if (!form.contains(e.relatedTarget)) form.classList.remove("drop"); });
      form.addEventListener("drop", (e) => {
        e.preventDefault();
        form.classList.remove("drop");
        if (e.dataTransfer && e.dataTransfer.files.length) addFiles(e.dataTransfer.files);
      });
      form.querySelector(".attached").addEventListener("click", (e) => {
        const x = e.target.closest(".x");
        if (!x) return;
        attached.splice(+x.dataset.i, 1);
        renderAttached();
        fitComposer();
        input.focus({ preventScroll: true });
      });
      app.appendChild(wrap);
    } else if (app.lastElementChild !== wrap) {
      app.appendChild(wrap);   // keeps it last (moving it would take the focus from its field)
    }
    const mark = wrap.querySelector(".fail");
    if (mark.title !== failNote) {
      mark.hidden = !failNote; mark.title = failNote; wrap.querySelector("#fail-why").textContent = failNote;
      if (failNote) announce(failNote);
    }
    const input = wrap.querySelector("textarea");
    if (input.value !== draft) input.value = draft;
    renderAttached();
    fitComposer();
    listenOnOpen();
  }

  // The composer's files as chips (name, size, a × to remove), over the text
  function renderAttached() {
    const box = app.querySelector(".composer .attached");
    if (!box) return;
    box.hidden = !attached.length;
    box.innerHTML = attached.map((f, i) => `<span class="chip">${clipIcon}<span class="nm">${esc(f.name)}</span><span class="sz">${fmtSize(f.size)}</span>` +
      `<button type="button" class="x" data-i="${i}" aria-label="Remove ${esc(f.name)}" title="Remove">${xIcon}</button></span>`).join("");
  }

  // Read as base64 here and sent with the question. Whether the model takes them (kinds, sizes) is Rondell's to say, by
  // the conversation's model, as the prompt bar does; this only keeps one message from growing past what any model takes.
  const MAX_ATTACH = 50e6;   // base64, all of them
  const b64Size = (n) => Math.ceil(n / 3) * 4;
  async function addFiles(list) {
    const picked = [...list];
    if ([...attached, ...picked].reduce((n, f) => n + b64Size(f.size), 0) > MAX_ATTACH) {
      failNote = "Up to 50 MB of files at a time.";
      return renderComposer();
    }
    const read = await Promise.all(picked.map((f) => new Promise((done) => {
      const r = new FileReader();
      r.onload = () => done({ name: f.name || "image.png", size: f.size, data: String(r.result).replace(/^data:[^,]*,/, "") });
      r.onerror = () => done(null);   // a folder, a file that went away
      r.readAsDataURL(f);
    })));
    attached.push(...read.filter(Boolean));
    failNote = "";
    renderComposer();
  }

  function fitComposer() {
    const wrap = app.querySelector(".composer-wrap");
    if (!wrap) return;
    const input = wrap.querySelector("textarea"), button = wrap.querySelector(".send");
    input.style.height = "auto";
    input.style.height = Math.min(input.scrollHeight, 200) + "px";
    // A field that's disabled loses the focus: while the turn runs it waits on Stop, so the keyboard stays here
    const had = document.activeElement === input || document.activeElement === wrap.querySelector(".attach");
    input.disabled = !!running;
    wrap.querySelector(".attach").disabled = !!running;
    // Voice: in an empty composer Send's place is the mic, while listening it's Stop; with text a quiet mic sits
    // beside the paperclip
    const empty = !input.value.trim() && !attached.length, v = voice.on && !running;
    const mode = running ? "stop" : v && voice.state === "on" ? "listen" : v && empty && !voice.state ? "mic" : "send";
    const mic = wrap.querySelector(".mic"), tint = (b, on) => { b.classList.toggle("warn", on && voice.err === "no-memory"); b.classList.toggle("bad", on && voice.err === "mic-blocked"); };
    button.dataset.mode = mode;
    button.disabled = mode === "send" && empty;
    if (had && running) button.focus({ preventScroll: true });
    button.innerHTML = mode === "stop" || mode === "listen" ? stopIcon : mode === "mic" ? micIcon(voice.err) : sendIcon;
    button.setAttribute("aria-label", { stop: "Stop", listen: "Stop listening", mic: "Talk", send: "Send" }[mode]);
    tint(button, mode === "mic");
    mic.hidden = !(v && !voice.state && !empty);
    if (!mic.hidden) { mic.innerHTML = micIcon(voice.err); tint(mic, true); }
    paintVoice();
  }

  // --- Voice input ----------------------------
  // Rondell says whether the page may listen (qsVoice {op: "voice", on, hold, listen, device, devices}: after stream-ready
  // and when Settings change). Listening, a waveform runs at the field's right end (voiceLevel) and the words still being
  // heard stand dimmer after the caret: they're in the field already (voice.range), drawn by a mirror under its
  // transparent text, until voiceFinal replaces them. Recording starts at once: until voiceReady (the model loaded) three
  // dots wait after the caret, and voiceBehind (a backlog) shows one. Posts voiceStart, voiceStop (finish what was
  // heard), voiceCancel, voiceDevice:<id>, voiceHold:<0|1>, voicePrivacy. What was heard is never logged (N3).
  const WAVE = 10;
  const VOICE_ERR = { "no-memory": "Not enough memory to listen", "mic-blocked": "Microphone blocked in Windows", "no-mic": "No microphone found" };
  const VOICE_FAIL = "Voice input couldn't start";
  const voice = { on: false, hold: false, listen: false, device: "default", devices: [], state: "", ready: false, behind: false, err: "",
    range: null, before: null, writing: false, opened: false, mic: false, levels: [] };   // state: "" | "on" (listening) | "stopping" (finishing what was heard); mic: it opened
  const voiceParts = () => {
    const w = app.querySelector(".composer-wrap");
    return w && { form: w.querySelector("form"), input: w.querySelector("textarea"), mirror: w.querySelector(".vmirror"), wave: w.querySelector(".vwave") };
  };
  // A space before what was heard, except at the start, after a space, before punctuation or between CJK characters
  const CJK = /[　-ヿ㐀-鿿가-힯豈-﫿＀-￯]/;
  const joined = (prev, text) => (!text || !prev || /\s/.test(prev) || /^[.,!?;:)\]}»”’、。，．！？]/.test(text) || (CJK.test(prev) && CJK.test(text[0])) ? text : " " + text);

  function voiceStart() {
    const c = voiceParts();
    if (!c || !voice.on || running || voice.state) return;
    closeVoiceMenu();
    if (voice.err === "mic-blocked") { voice.err = ""; post("voicePrivacy"); return fitComposer(); }   // Windows' microphone page; the next click listens
    voice.err = "";
    if (failNote === VOICE_FAIL || Object.values(VOICE_ERR).includes(failNote)) failNote = "";
    Object.assign(voice, { state: "on", ready: false, mic: false, behind: false, levels: [] });
    c.input.focus({ preventScroll: true });
    const at = c.input.selectionEnd;
    c.input.setSelectionRange(at, at);
    voice.range = { start: at, end: at };
    post("voiceStart");
    renderComposer();
    paintWave();
  }
  function voiceStop() {
    if (voice.state !== "on") return;
    voice.state = "stopping";
    post("voiceStop");
    fitComposer();
  }
  function voiceCancel() {
    post("voiceCancel");
    Object.assign(voice, { state: "", range: null, before: null });
  }
  function listenOnOpen() {
    if (voice.opened || !voice.on || !voice.listen || running || !voiceParts()) return;
    voice.opened = true;
    voice.err = "";   // only listens: never opens Windows' microphone page by itself
    voiceStart();
  }
  // What was heard goes over the range (a partial keeps the caret before it; a final moves it past)
  function heard(input, text, final) {
    const r = voice.range || (voice.range = { start: input.selectionEnd, end: input.selectionEnd });
    const t = joined(input.value.slice(0, r.start).slice(-1), text.trim());
    let s = input.selectionStart, e = input.selectionEnd;
    const d = t.length - (r.end - r.start), atRange = s === r.start && e === r.start;
    voice.writing = true;
    input.setRangeText(t, r.start, r.end);
    voice.writing = false;
    if (atRange) { if (final) s = e = r.start + t.length; }
    else { if (s >= r.end) s += d; if (e >= r.end) e += d; }
    input.setSelectionRange(s, e);
    voice.range = final ? (voice.state ? { start: r.start + t.length, end: r.start + t.length } : null) : { start: r.start, end: r.start + t.length };
    draft = input.value;
  }
  // The reader's own edit before the words being heard moves them (one into them cancelled already, beforeinput)
  function voiceEdited(input) {
    const b = voice.before, r = voice.range;
    voice.before = null;
    if (b && r && b.e <= r.start) { const d = input.value.length - b.len; r.start += d; r.end += d; }
  }
  function dropHeard() {
    const c = voiceParts(), r = voice.range;
    if (c && r && r.end > r.start) heard(c.input, "", true);
    Object.assign(voice, { state: "", range: null, before: null });
  }

  function paintVoice() {
    const c = voiceParts();
    if (!c) return;
    const shown = !!voice.state && !!voice.range;
    c.form.classList.toggle("listening", voice.state === "on");
    c.form.classList.toggle("heard", shown);
    c.mirror.hidden = !shown;
    if (!shown) return;
    const v = c.input.value, r = voice.range;
    const mark = voice.state === "on" && !voice.ready ? '<span class="vind dots"><i></i><i></i><i></i></span>' : voice.behind ? '<span class="vind behind"></span>' : "";
    c.mirror.innerHTML = esc(v.slice(0, r.start)) + `<span class="pt">${esc(v.slice(r.start, r.end))}</span>${mark}` + esc(v.slice(r.end)) + "\u200b";
    Object.assign(c.mirror.style, { left: c.input.offsetLeft + "px", top: c.input.offsetTop + "px", width: c.input.clientWidth + "px", height: c.input.clientHeight + "px" });
    c.mirror.scrollTop = c.input.scrollTop;
  }
  // The newest level at the right; silence is a flat row of dots
  function paintWave() {
    const c = voiceParts();
    if (!c) return;
    const bars = c.wave.children, L = voice.levels;
    for (let i = 0; i < bars.length; i++) bars[i].style.transform = `scaleY(${Math.max(0.1, Math.min(1, (L[L.length - bars.length + i] || 0) * 1.4))})`;
  }

  // The mic (Send's place or the quiet one): a click toggles; with Hold to record the press listens until the release
  // (a key still toggles); a right-click opens the microphone menu
  function wireMic(b) {
    const mode = () => (b.classList.contains("mic") ? "mic" : b.dataset.mode);
    b.addEventListener("click", (e) => {
      const m = mode();
      if (m !== "mic" && m !== "listen") return;
      e.preventDefault();
      if (voice.hold && e.detail && m === "mic") return;   // (Stop still stops: listening that a press didn't start)
      if (m === "listen") voiceStop(); else voiceStart();
    });
    b.addEventListener("pointerdown", (e) => {
      if (!voice.hold || e.button !== 0 || mode() !== "mic") return;
      e.preventDefault();
      voiceStart();
      addEventListener("pointerup", voiceStop, { once: true });
    });
    b.addEventListener("contextmenu", (e) => {
      const m = mode();
      if (!voice.on || (m !== "mic" && m !== "listen")) return;
      e.preventDefault();
      openVoiceMenu(b);
    });
  }

  // The microphone menu, the shared list (lib/menu.js): Default, Communications, each microphone (a check on the one in
  // use), a hairline, Hold to record
  let vmenu = null;
  function openVoiceMenu(anchor) {
    const mics = [{ id: "default", name: "Default" }, { id: "communications", name: "Communications" },
      ...voice.devices.filter((d) => d && d.id && d.id !== "default" && d.id !== "communications")];
    vmenu = rondellMenu.open({
      anchor, label: "Microphone", align: "end", value: voice.device,
      items: [...mics.map((d) => ({ value: d.id, label: d.name })), "-",
        { switch: true, label: "Hold to record", checked: voice.hold, onChange: (on) => { voice.hold = on; post("voiceHold:" + (on ? 1 : 0)); } }],
      onPick: (it) => { voice.device = it.value; post("voiceDevice:" + it.value); },
      onClose: () => { vmenu = null; },
    });
    if (vmenu) vmenu.el.classList.add("vmenu");
  }
  function closeVoiceMenu(refocus) {
    if (vmenu) rondellMenu.close(!!refocus);
  }

  // Rondell's voice ops (answer.rs; the same ops the notes page gets through notesHost)
  window.qsVoice = (op) => {
    if (!op || !panelMode) return;
    const c = voiceParts();
    if (op.op === "voice") {
      Object.assign(voice, { on: !!op.on, hold: !!op.hold, listen: !!op.listen, device: String(op.device || "default"), devices: Array.isArray(op.devices) ? op.devices : [] });
      if (!voice.on) closeVoiceMenu();
      if (!voice.on && voice.state) { post("voiceCancel"); dropHeard(); }   // the words still being heard go
      if (c) fitComposer();
      return listenOnOpen();
    }
    if (!voice.state) return;   // after Enter or a cancel: what still comes is dropped
    if (op.op === "voiceLevel") {
      voice.levels.push(+op.v || 0);
      if (voice.levels.length > WAVE) voice.levels.shift();
      return paintWave();
    }
    if (op.op === "voiceReady") voice.ready = true;
    else if (op.op === "voiceListening") voice.mic = true;
    else if (op.op === "voiceBehind") voice.behind = !!op.v;
    else if (op.op === "voicePartial" && c) heard(c.input, String(op.text || ""), false);
    else if (op.op === "voiceFinal" && c) heard(c.input, String(op.text || ""), true);
    else if (op.op === "voiceDone") dropHeard();
    else if (op.op === "voiceError") {
      // A microphone lost after voiceListening: the take's last words and voiceDone still come. One that didn't open
      // (its voiceDone follows, dropped), or any other error: nothing more for these words
      if (voice.state === "on" && voice.mic && (op.code === "no-mic" || op.code === "mic-blocked")) voice.state = "stopping";
      else dropHeard();
      voice.err = String(op.code || "");
      failNote = VOICE_ERR[voice.err] || VOICE_FAIL;
      return renderComposer();
    }
    if (c) fitComposer();
  };

  // --- Asking and waiting -----------------------------------------------------------------------------------------
  const newNonce = () => Array.from(crypto.getRandomValues(new Uint8Array(8)), (b) => b.toString(16).padStart(2, "0")).join("");

  // text: the question; retryOf: the nonce of a failed turn to ask again (it is replaced; Rondell sends its files again);
  // files: the composer's
  function send(text, retryOf, files = []) {
    const nonce = newNonce(), created = new Date().toISOString();
    failNote = "";
    let t;
    if (retryOf && retryOf === current.nonce) {
      // Its seconds and its wait count from now (the old deadline, or a created long ago, would give up at once)
      Object.assign(current, { kind: "pending", nonce, error: "", parts: [], sources: [], queries: [], asked: created, deadline: 0 });
      app.querySelector(".first").dataset.nonce = nonce;
      t = current;
    } else if (retryOf) {
      const old = turnFor(retryOf), list = current.followups;
      t = { pending: true, question: text, created, nonce, files: old.files };
      list[list.indexOf(old)] = t;
      const sec = app.querySelector(`[data-nonce="${CSS.escape(retryOf)}"]`);
      sec.replaceWith(turnSection(t));
    } else {
      draft = "";
      t = { pending: true, question: text, created, nonce, local: true, files: files.map((f) => f.name), attach: files };
      (current.followups = current.followups || []).push(t);
      app.querySelector(".composer-wrap").before(turnSection(t));
    }
    foldPrompts(app.querySelector(`[data-nonce="${CSS.escape(nonce)}"]`) || app);
    wait(nonce);
    post("followup:" + JSON.stringify({ file: pageName, text, nonce, retry: retryOf || "", files: files.map((f) => ({ name: f.name, data: f.data })) }));
    renderTurn(t);
    renderComposer();
    const sec = app.querySelector(`[data-nonce="${CSS.escape(nonce)}"]`);
    if (sec && sec.scrollIntoView) sec.scrollIntoView({ block: "start", behavior: still.matches ? "auto" : "smooth" });
  }

  function wait(nonce) {
    running = nonce;
    fit.streaming = true;
    if (sr) sr.textContent = "";
    if (!live.has(nonce)) live.set(nonce, { parts: [], md: "", head: "", sources: [], queries: [], phase: "waiting", query: "", note: "", heard: Date.now(), deadline: 0, open: false, shown: 0, left: 0 });
  }

  // The turn is over (final data, an error, or given up): the page no longer waits
  function settle(nonce, note) {
    if (running === nonce) running = "";
    if (!running) Object.assign(fit, { streaming: false, floor: 0 });
    live.delete(nonce);
    if (note) failNote = note;
    renderComposer();
    // Back to the composer, unless the reader has moved on (a selection, another control)
    const input = app.querySelector(".composer textarea"), at = document.activeElement;
    if (input && panelMode && !running && (!at || at === document.body || at.matches(".composer .send")) && getSelection().isCollapsed) input.focus({ preventScroll: true });
  }

  // A turn that failed without final data from the worker (error push, nothing sent, no answer in time)
  function fail(nonce, error, retry) {
    const t = turnFor(nonce);
    if (!t || !isPending(t)) return settle(nonce, "");
    const L = live.get(nonce) || { parts: [], sources: [], queries: [] };
    const done = { nonce, error, retry: !!retry, parts: L.parts, sources: L.sources, queries: L.queries, stop: "" };
    if (t === current) Object.assign(current, done, { kind: "answer", followup: false });
    else {
      // Never sent (Rondell refused it): the question and its files go back into the composer
      if (t.local && !L.parts.length && !retry) {
        draft = t.question;
        attached = [...(t.attach || []), ...attached];
      }
      Object.assign(t, done, { pending: false });
      delete t.pending;
    }
    settle(nonce, "");
    renderTurn(t);
    fit.ask();
    announce(failure(error));
  }

  // --- Pushes from the worker (via Rondell) ----------------------------------------------------------
  // op: "status" {phase, query, note, deadline}, "delta" {t, c}, "media" {m}, "sources" {sources, queries}, "done" {data},
  // "error" {error, retry, busy}. An array is a replay (the page opened while the turn was already streaming).
  const pendingRender = new Set();
  let renderTimer = 0;
  // At most one render a frame, in the frame after the push (the worker pushes every 40 ms at most)
  function scheduleRender(nonce) {
    pendingRender.add(nonce);
    renderTimer = renderTimer || requestAnimationFrame(flushRender);
  }
  function flushRender() {
    renderTimer = 0;
    atEnd();
    const nonces = [...pendingRender];
    pendingRender.clear();
    nonces.forEach((nonce) => {
      const t = turnFor(nonce), L = live.get(nonce), body = t && bodyOf(t);
      if (t && L && body && isPending(t)) {
        const article = body.querySelector(".answer");
        if (!article) renderTurn(t);   // the first text: the turn gets its article
        else {
          paintLive(article, L);
        }
        if (L.left) scheduleRender(nonce);
      }
    });
    keepUp();
  }

  // What streamed in comes out as it comes, a burst spread out: each new piece moves the time by which everything so far
  // is shown to 0.3 ms a character from now, less a frame (150 ms at most), and each frame shows its share of what's left
  // until then. A steady stream's pieces (~40 characters every 40 ms) show whole in the frame after they arrive, one render
  // each; a 500-character burst takes 130 ms. Whole words, unless a word runs past 16 characters (a long address comes out
  // as it goes). A replay, reduced motion and the end of the turn show it at once.
  const PACE = 0.3, PACE_MAX = 150, FRAME = 1000 / 60;
  function paintLive(article, L, final) {
    const md = L.md, now = performance.now();
    let cut = md.length;
    if (!L.instant && !still.matches && L.shown < md.length) {
      if (md.length > (L.known || 0)) {   // new text: from idle, the first frame shows one frame's share
        if (!L.left) L.paintAt = now - FRAME;
        L.until = Math.max(L.until || 0, now + Math.min(PACE_MAX, (md.length - L.shown) * PACE - FRAME));
      }
      const dt = Math.min(now - L.paintAt, 50), rest = L.until - now;
      if (rest > 0) {
        cut = L.shown + Math.ceil((md.length - L.shown) * dt / (rest + dt));
        const space = md.slice(cut, cut + 16).search(/\s/);
        if (space >= 0) cut += space;
        else if (/[\uDC00-\uDFFF]/.test(md.charAt(cut))) cut++;   // never half a character
        if (md.lastIndexOf(OPEN, cut - 1) > md.lastIndexOf(CLOSE, cut - 1)) cut = md.indexOf(CLOSE, cut) + 1 || md.length;
        cut = Math.min(cut, md.length);
      }
    }
    Object.assign(L, { instant: false, shown: cut, left: md.length - cut, paintAt: now, known: md.length });
    streamBlocks(article, md.slice(0, cut), L.sources, L.parts, final);
  }

  // A streaming answer renders block by block (marked's top-level tokens, each with the blank lines after it): a block
  // with two more after it is final (text still to come can't change it) and keeps its DOM, so a selection in it and the
  // scroll position stay; the last ones render again only when their text changed. So a push costs the same in a long
  // answer as in a short one. renderMarkdown draws each block, as it draws a turn once it's done.
  // mdOf in reverse, so a block's citations come out as chips and its files (all: the turn's parts, which hold them) as
  // the parts they were
  const partsOf = (md, all) => {
    const bits = md.split(/\uE000([\d,]*)\uE001/), parts = [];
    for (let i = 0; i < bits.length; i += 2) {
      bits[i].split(/\uE002(\d+)\uE003/).forEach((t, k) => parts.push(k % 2 ? { t: "", c: [], m: ((all || [])[+t] || {}).m } : { t, c: [] }));
      parts[parts.length - 1].c = i + 1 < bits.length ? bits[i + 1].split(",").filter(Boolean) : [];
    }
    return parts;
  };
  // The streaming tail's half-written inline Markdown, closed for drawing (an idea of Vercel's Streamdown, written anew here), so "**bol" shows
  // bold, "`co" code and a link whose address is still coming a link, not raw marks that restyle the rest once closed. Only the last
  // paragraph (or list item, table row, heading) of the last block, never in a code fence or math block; a mark with
  // nothing after it yet is left out. Any other block, and the whole turn once done, draws from the text as written.
  const remend = (raw) => {
    if (/^ {0,3}(`{3,}|~{3,}|\$\$|\\\[)/.test(raw)) return raw;
    const body = raw.trimEnd(), tail = raw.slice(body.length), para = body.lastIndexOf("\n\n"), line = body.lastIndexOf("\n") + 1;
    let from = para < 0 ? 0 : para + 2;
    if (/^\s*([-*+]\s|\d+[.)]\s|\||#)/.test(body.slice(line))) from = line;   // a list item, table row or heading: its own line
    let seg = body.slice(from);
    const close = [], blank = (m) => " ".repeat(m.length);
    // Inline code first (the innermost: inside it nothing else is a mark), then a link's address, then emphasis
    if (((seg.match(/`+/g) || []).filter((m) => m.length === 1).length) % 2) {
      const at = seg.lastIndexOf("`");
      if (seg.slice(at + 1).trim()) close.push("`");
      else seg = seg.slice(0, at);
    }
    const plain = seg.replace(/`[^`]*`?/g, blank).replace(/\$(?![\s\d])[^$\n]*\$?/g, blank);
    // A link whose address is still coming: close it; a "[text" with no "]" yet: hide its bracket
    if (/\[[^\]\n]*\]\([^)\s]*$/.test(plain)) close.push(")");
    else {
      const open = /(^|[^!\\])\[(?![\^ ])[^\]\n]*$/.exec(plain);
      if (open) seg = seg.slice(0, open.index + open[1].length) + seg.slice(open.index + open[1].length + 1);
    }
    // Marks that can open or close (not "a * b" or "2*3"; the end of the text is a word still coming)
    const p = plain.replace(/\]\([^)\s]*\)?/g, blank).replace(/^\s*[*+-]\s/, blank), re = /\*+|~~/g, word = /[\p{L}\p{N}]/u;
    let stars2 = 0, stars1 = 0, tildes = 0, m;
    while ((m = re.exec(p))) {
      const before = p[m.index - 1], after = p[m.index + m[0].length];
      if (/\s/.test(before || " ") && /\s/.test(after || "x")) continue;
      if (m[0] === "*" && word.test(before || "") && word.test(after || "")) continue;
      if (m[0] === "~~") tildes++;
      else { stars2 += m[0].length >= 2 ? 1 : 0; stars1 += m[0].length % 2; }
    }
    const lone = (mark) => {   // the unmatched mark has nothing after it yet: leave it out
      const at = seg.lastIndexOf(mark);
      if (at >= 0 && !seg.slice(at + mark.length).trim()) { seg = seg.slice(0, at).trimEnd(); return true; }
      return false;
    };
    const t = tildes % 2 && !lone("~~"), s2 = stars2 % 2 && !lone("**"), s1 = stars1 % 2 && !lone("*");
    if (s1) close.push("*");
    if (s2) close.push("**");
    if (t) close.push("~~");
    if (!close.length && seg === body.slice(from)) return raw;
    return body.slice(0, from) + seg.trimEnd() + close.join("") + tail;
  };
  // A growing code fence (the last block, still open) gets only its new text, put in its <code> as marked writes it (the
  // content less up to two trailing line breaks, plus one): no parse or sanitizing per frame. Only while marked's own token
  // (tok) is the same open fence: its text, drawn, must be the same. Citations and files in code are dropped, as drawn.
  const codeText = (s) => s.replace(/\uE000[\d,]*\uE001|\uE002\d+\uE003/g, "").replace(TOKENS, "");
  const fenceText = (raw, tok) => {
    const m = /^(`{3,}|~{3,})([^\n`]*)\n/.exec(raw);
    if (!m || !tok || tok.type !== "code" || new RegExp("\\n {0,3}" + m[1] + "[~`]*[ \\t]*(\\n|$)").test(raw.slice(m[0].length - 1))) return null;
    const text = codeText(raw.slice(m[0].length).replace(/\n?\n?$/, "\n"));
    return text === codeText(tok.text.replace(/\n$/, "") + "\n") ? { head: m[0], text } : null;
  };
  function streamBlocks(article, md, sources, all, final) {
    if (openuiAnswer(article, md, final, sources, (text) => { renderMarkdown(article, partsOf(text, all), sources); enhance(article.parentElement, true); }))
      return;
    if (!window.marked) return renderMarkdown(article, partsOf(md, all), sources), enhanceBlocks(article);
    setupMarked();
    // fixed: the final blocks' Markdown; end: how many of the article's nodes are theirs (enhance only wraps one in one)
    let s = article.blocks;
    // The text only grows, and a citation rewrites only the last part's trailing blank, never in a fixed block (two
    // non-blank blocks follow it), so a fixed prefix stays one; a replay is a new page, and instant only moves the cut
    if (!s || md.length < s.fixed.length || (s.sources !== sources && s.fixed.includes(OPEN))) {
      s = article.blocks = { fixed: "", end: 0, list: [] };
      article.replaceChildren();
    }
    s.sources = sources;
    const raws = [], toks = [];
    marked.lexer(md.slice(s.fixed.length)).forEach((tok) => {
      if (tok.type === "space" && raws.length) raws[raws.length - 1] += tok.raw;
      else { raws.push(tok.raw); toks.push(tok); }
    });
    // src: what a block is drawn from (the tail closed by remend while streaming)
    const srcOf = (k) => (k === raws.length - 1 && !final ? remend(raws[k]) : raws[k]);
    let i = 0;
    const same = (b, k) => (k === raws.length - 1 ? b.src === srcOf(k) : b.src.trimEnd() === raws[k].trimEnd());
    while (i < raws.length && i < s.list.length && same(s.list[i], i)) s.list[i].raw = raws[i++];
    // The last block is the same open code fence with more lines: only they go in
    const tb = s.list[i], f = tb && i === raws.length - 1 && i === s.list.length - 1 && tb.fence && !final && fenceText(raws[i], toks[i]);
    const code = f && f.head === tb.fence.head && f.text.startsWith(tb.fence.text.slice(0, -1)) && tb.fence.code.isConnected && tb.fence.code;
    if (code && code.firstChild && code.firstChild.nodeType === 3 && code.childNodes.length === 1) {
      code.firstChild.data = f.text;
      Object.assign(tb, { raw: raws[i], src: raws[i], fence: Object.assign(tb.fence, { text: f.text }) });
      i++;
    }
    if (i < raws.length || i < s.list.length) {
      const gone = s.list.splice(i), keep = i ? s.list[i - 1].end : s.end, now = performance.now();
      while (article.childNodes.length > keep) article.lastChild.remove();
      raws.slice(i).forEach((raw, k) => {
        const box = document.createElement("div"), src = srcOf(i + k);
        renderMarkdown(box, partsOf(src, all), sources);
        const ft = i + k === raws.length - 1 && !final && fenceText(raw, toks[i + k]), pre = ft && box.children.length === 1 && box.firstElementChild.matches("pre") && box.firstElementChild;
        const fence = pre && pre.firstChild && pre.firstChild.tagName === "CODE" && pre.firstChild.textContent === ft.text ?{ head: ft.head, text: ft.text, code: pre.firstChild } : null;
        // A new block fades in; drawn again while it does, it carries on from where its fade is
        const born = gone[k] ? gone[k].born : now, age = now - born;
        if (age < 240) box.childNodes.forEach((n) => { if (n.nodeType === 1) { n.classList.add("fresh"); n.style.animationDelay = -age + "ms"; } });
        enhanceBlocks(box);   // after the fade classes, as the whole-answer pass came after them (done strips them)
        article.append(...box.childNodes);
        s.list.push({ raw, src, fence, born, end: article.childNodes.length });
      });
    }
    while (s.list.length > 2) {
      const b = s.list.shift();
      s.fixed += b.raw;
      s.end = b.end;
    }
  }

  // --- Following the end --------------------------------------------------------------------------------------------
  // While the reader is at the end, a streaming turn keeps it in view, gliding (at once with reduced motion); scrolling
  // up stops that, and a round button (or End) brings it back. In the panel the page first lets the panel grow to the
  // height it just asked for, so it never scrolls inside a window that's about to get taller.
  const scroller = document.scrollingElement || root;
  let follow = true, lastTop = 0, glide = 0;
  const gap = () => scroller.scrollHeight - scroller.clientHeight - scroller.scrollTop;
  const atEnd = () => { if (gap() <= 2) follow = true; };
  const toEnd = document.createElement("button");
  toEnd.type = "button";
  toEnd.className = "to-end";
  toEnd.innerHTML = downIcon;
  toEnd.setAttribute("aria-label", "Jump to the end");
  document.body.appendChild(toEnd);
  function showToEnd() {
    const on = !follow && gap() > 2;
    if (on) {   // above the composer, which sticks to the bottom
      const wrap = app.querySelector(".composer-wrap");
      toEnd.style.bottom = (wrap ? wrap.offsetHeight : 16) + "px";
    }
    toEnd.classList.toggle("on", on);
  }
  // The panel is still growing to what the page asked for, or its glass is still uncovering what's new
  const growing = () => {
    if (!panelMode || fit.maxed) return false;
    const now = performance.now(), need = Math.ceil(document.body.getBoundingClientRect().height);
    if (now < fit.revealing) return true;
    if (need <= innerHeight) return false;
    if (need > fit.asked) return true;   // about to ask
    fit.over = fit.over || now;
    if (now - fit.over < 150) return true;
    fit.maxed = true;   // it didn't grow: it's as tall as it gets
    return false;
  };
  // While a turn streams the view stays on its end: what's new is in view in the frame it's drawn, no easing behind it.
  // A jump from further up than a screen still glides, and so does catching up on what came while the panel grew (held:
  // since when; until within 40 px of the end or 300 ms on, as the text keeps coming).
  let held = 0;
  const snaps = (g) => {
    if (held && (g <= 40 || performance.now() - held > 300)) held = 0;
    return still.matches || g < 2 || (fit.streaming && !held && g <= innerHeight);
  };
  function glideToEnd() {
    glide = 0;
    const g = gap();
    if (!follow || g <= 0.5) { held = 0; return; }
    if (growing()) held = performance.now();
    else {
      scroller.scrollTop = snaps(g) ? scroller.scrollHeight : scroller.scrollTop + Math.max(1, g * 0.15);
      lastTop = scroller.scrollTop;
    }
    glide = requestAnimationFrame(glideToEnd);
  }
  // After layout, before paint: the frame that draws new text also scrolls to it
  new ResizeObserver(() => {
    const g = gap();
    if (!follow || !fit.streaming || g <= 0.5 || !snaps(g)) return;
    if (growing()) { held = performance.now(); return keepUp(); }
    scroller.scrollTop = scroller.scrollHeight;
    lastTop = scroller.scrollTop;
  }).observe(app);
  function keepUp() {
    if (follow && !glide) glide = requestAnimationFrame(glideToEnd);
    showToEnd();
  }
  const toTheEnd = () => { follow = true; keepUp(); };
  toEnd.addEventListener("click", toTheEnd);
  addEventListener("scroll", () => {
    const top = scroller.scrollTop;
    if (gap() <= 2) follow = true;
    else if (top < lastTop - 1) follow = false;   // the reader scrolled up (the glide only goes down)
    lastTop = top;
    showToEnd();
  }, { passive: true });
  // Said before the scroll happens, so the glide doesn't pull back against it
  addEventListener("wheel", (e) => { if (e.deltaY < 0 && scroller.scrollTop > 0) follow = false; }, { passive: true });
  document.addEventListener("keydown", (e) => {
    if (e.target.closest && e.target.closest("textarea, input")) return;
    if (e.key === "End") {
      e.preventDefault();
      toTheEnd();
    } else if (["ArrowUp", "PageUp", "Home"].includes(e.key) && scroller.scrollTop > 0) follow = false;
  });
  addEventListener("resize", () => {
    atEnd();
    keepUp();
  });

  window.qsStream = (msg) => {
    if (Array.isArray(msg)) {
      msg.forEach((m) => window.qsStream(m));
      live.forEach((L) => { L.instant = true; });   // what streamed before the page listened shows at once
      return;
    }
    if (!msg || typeof msg !== "object") return;
    if (msg.file && msg.file !== pageName) return;
    const t = turnFor(msg.nonce);
    if (!t) return;
    if (msg.op === "done") return finished(msg.nonce, msg.data);
    if (msg.op === "error") {
      if (msg.busy && t.local) return fail(msg.nonce, msg.error, false);
      return isPending(t) ? fail(msg.nonce, msg.error, msg.retry) : undefined;
    }
    if (!isPending(t)) return;
    if (!running && isLast(t)) wait(msg.nonce);
    const L = live.get(msg.nonce) || (wait(msg.nonce), live.get(msg.nonce));
    L.heard = Date.now();
    if (msg.op === "status") {
      if (msg.deadline) L.deadline = msg.deadline;
      L.phase = msg.phase || L.phase;
      L.query = msg.query || (msg.phase === "searching" ? L.query : "");
      L.note = msg.note || "";
      tickTurn(t);
    } else if (msg.op === "delta") {
      if (msg.t) {
        if (!L.parts.length) L.parts.push({ t: "", c: [] });
        // L.md: L.head (every part but the last, which never change) + the last, as partMd writes it (a \r\n cut
        // between two pushes is one \n)
        const last = L.parts[L.parts.length - 1], add = String(msg.t).replace(TOKENS, "");
        L.md += (last.t.endsWith("\r") && add[0] === "\n" ? add.slice(1) : add).replace(/\r\n?/g, "\n");
        last.t += msg.t;
      }
      if (msg.c) {
        if (L.parts.length) {
          L.parts[L.parts.length - 1].c = msg.c;
          L.head += partMd(L.parts[L.parts.length - 1], L.parts.length - 1);   // the chips go before its trailing blank
        }
        L.parts.push({ t: "", c: [] });
        L.md = L.head;
      }
      scheduleRender(msg.nonce);
    } else if (msg.op === "media" && msg.m) {
      // A file the model made (an image): a part of its own, the text goes on in the next
      L.head = L.md + partMd({ m: msg.m }, L.parts.length);
      L.parts.push({ t: "", c: [], m: msg.m }, { t: "", c: [] });
      L.md = L.head;
      scheduleRender(msg.nonce);
    } else if (msg.op === "sources") {
      L.sources = msg.sources || [];
      L.queries = msg.queries || [];
      const body = bodyOf(t);
      const panel = body && body.querySelector(".sources-panel");
      L.open = !!(panel && !panel.hidden);
      atEnd();
      const row = body && body.querySelector(":scope > .pending");
      if (row) {
        body.querySelectorAll(":scope > .pending > .sources-btn, :scope > .sources-panel").forEach((e) => e.remove());
        const stop = row.querySelector(".stop");
        if (stop) stop.insertAdjacentHTML("beforebegin", sourcesBtn(L.sources, L.queries, L.open));
        else row.insertAdjacentHTML("beforeend", sourcesBtn(L.sources, L.queries, L.open));
        row.insertAdjacentHTML("afterend", sourcesPanel(L.sources, L.queries, L.open));
        wireSources(body);
      }
      tickTurn(t);   // a search with results now reads "Reading N sources…"
      keepUp();
    }
  };

  // The worker's final page data: the turn renders from it, everything else stays
  function finished(nonce, d) {
    if (!d) return;
    const t = turnFor(nonce);
    let fin = d.nonce === nonce ? d : (d.followups || []).find((x) => x.nonce === nonce);
    if (!fin || !t) return;
    // What streamed in and hasn't come out yet shows at once. When the final text is what streamed, the turn keeps the
    // streamed blocks (no second parse and layout of the whole answer; a selection in them stays) and only gets what a
    // complete turn adds. What spans blocks renders differently drawn block by block, so then the turn renders whole: a
    // link definition ("[x]: url", in a quote too) and HTML blocks (a <details> holds the Markdown up to its </details>).
    const L = live.get(nonce), body = bodyOf(t), article = L && body && body.querySelector(".answer");
    const spans = (md) => {
      if (!window.marked || !/\]:|^ {0,3}</m.test(md)) return false;
      const toks = marked.lexer(md);
      return Object.keys(toks.links || {}).length > 0 || toks.some((x) => x.type === "html");
    };
    let kept = null;
    if (article && isPending(t)) {
      const urls = (list) => JSON.stringify((list || []).map((s) => s.url));
      const md = mdOf(fin.parts);
      kept = md === mdOf(L.parts) && urls(fin.sources) === urls(L.sources) && !spans(md) ? article : null;
      if (kept || L.left || pendingRender.has(nonce)) {
        L.instant = true;
        paintLive(article, L, !!kept);
      }
    }
    pendingRender.delete(nonce);
    announce(fin.error ? failure(fin.error) : "Answer ready");
    atEnd();
    if (t === current) {
      const keep = current.followups;
      current = Object.assign(d, { followups: keep });
      nonceOf(current);
      settle(nonce, "");
      renderTurn(current, kept);
    } else {
      const list = current.followups;
      list[list.indexOf(t)] = fin;
      settle(nonce, "");
      renderTurn(fin, kept);
    }
    renderComposer();
    fit.ask();
    keepUp();
  }

  // Rondell couldn't start the follow-up (answer.rs → qsFollowFailed)
  window.qsFollowFailed = (nonce) => {
    const n = nonce || running;
    if (n) fail(n, "The follow-up couldn't be sent.", false);
  };

  // Status line and giving up: the worker stops by its deadline (pushed with every status); the page gives up a minute
  // after that, or when nothing was heard for 4 minutes (the worker's read timeout is 3)
  // What the model is doing now, from what was pushed so far (whatever order a replay brings it in: rule T28)
  const phaseText = (L) => {
    if (L.note) return L.note;
    if (L.phase === "searching") {
      if (!L.query) return "Searching the web…";
      const q = (L.queries || []).find((x) => x.query === L.query), n = q && q.results ? q.results.length : 0;
      return n ? `Reading ${n} source${n === 1 ? "" : "s"}…` : `Searching “${L.query}”…`;
    }
    return L.phase === "writing" ? "Writing…" : L.phase === "thinking" ? "Thinking…" : "Waiting for the model…";
  };
  function tickTurn(t) {
    const body = bodyOf(t);
    if (!body || !isPending(t)) return;
    const L = live.get(t.nonce), phase = body.querySelector(".phase");
    const text = L ? phaseText(L) : "Waiting for the model…";
    if (phase && phase.textContent !== text) phase.textContent = text;
    if (running === t.nonce) announce(text);
  }
  const giveUp = (t) => {
    const L = live.get(t.nonce), now = Date.now();
    const deadline = (L && L.deadline) || t.deadline || 0;
    if (deadline && now > deadline + 60000) return true;
    if (!deadline && now - new Date(t.asked || t.created).getTime() > 12 * 60000) return true;
    return panelMode && L && now - L.heard > 240000;
  };
  setInterval(() => {
    [current, ...(current.followups || [])].forEach((t) => {
      if (!isPending(t)) return;
      tickTurn(t);
      if (!giveUp(t)) return;
      // A worker still at it stops too, so it can't fill the page in behind the note
      post("stop:" + JSON.stringify({ file: pageName, nonce: t.nonce }));
      // In the panel the note gets its Retry; in a browser nothing can ask again from here, so it says where
      fail(t.nonce, panelMode ? "No answer arrived." : "No answer arrived. Ask again from Rondell.", panelMode);
    });
  }, 250);

  // --- Enhancements: links, tables, code (highlighted once the turn is complete), diagrams, Copy, sources ----------
  // Diagram colours are the page's tokens (template.html :root), so the theme and a new palette need no change here
  const token = (name) => getComputedStyle(root).getPropertyValue(name).trim();
  const loadMermaid = () => mermaidReady || (mermaidReady = new Promise((resolve, reject) => {
    const s = document.createElement("script");
    s.src = "../lib/mermaid.min.js";
    s.onload = () => {
      const [surface, surface2, text, line] = ["--surface", "--surface-2", "--text", "--text-3"].map(token);
      mermaid.initialize({
        startOnLoad: false, securityLevel: "strict", theme: "base",
        // An answer's diagram can't bring CSS of its own (init directives, front matter): it could load an address
        secure: ["secure", "securityLevel", "startOnLoad", "maxTextSize", "suppressErrorRendering", "maxEdges", "themeCSS", "themeVariables", "fontFamily", "altFontFamily", "dompurifyConfig", "htmlLabels", "flowchart"],
        // Labels are drawn into the page before anything else cleans them: only the text formatting mermaid's own label
        // markup and Markdown strings use (i: fa icons), no media, SVG, inline CSS or src in one (this replaces mermaid's
        // own {FORBID_TAGS: ["style"]})
        dompurifyConfig: {
          ALLOWED_TAGS: ["b", "strong", "i", "em", "u", "s", "del", "sub", "sup", "small", "br", "span", "div", "p", "code", "a", "ul", "ol", "li"],
          ALLOWED_ATTR: ["class", "title", "href"]
        },
        themeVariables: {
          background: surface, primaryColor: surface2, primaryTextColor: text,
          primaryBorderColor: line, lineColor: line, secondaryColor: surface2,
          tertiaryColor: surface, noteBkgColor: surface2, noteTextColor: text,
          noteBorderColor: line, fontFamily: token("--sans")
        }
      });
      resolve();
    };
    s.onerror = reject;
    document.head.appendChild(s);
  }));

  // --- OpenUI answers (Settings: panel.openui; the prompt is Rust's core/answers/openui-prompt.txt) ------------------
  // With Intelligent UI on (data-openui="on"), a reply whose first line is an openui-lang statement renders with the
  // vendored OpenUI bundle (React), loaded the first time one comes; any other reply, one that draws nothing, and every
  // reply with it off (a reply or an imported chat can't turn it on) is Markdown. Only these components render, the ones
  // tools/openui-prompt.js names: none loads an image from the web or acts on a click; Card's sources (favicons from
  // Google) are dropped, and no string a component gets can hold a Markdown image or an <img> (ouQuiet)
  const OPENUI_KEEP = ["Card", "Tabs", "TabItem", "Accordion", "AccordionItem", "Steps", "StepsItem", "Separator", "CardHeader", "InlineHeader", "TextContent", "MarkDownRenderer", "Callout", "TextCallout", "CodeBlock", "TagBlock", "Table", "Col", "EntityList", "BarChart", "HorizontalBarChart", "LineChart", "AreaChart", "Series", "PieChart"];
  const OU_LINE = /^[A-Za-z_]\w*\s*=\s*[A-Z]\w*\s*\(/;
  // Claude's citation tags in a string it escaped (Rust turns them into cited parts once the turn ends: turn.rs
  // literal_cites); while it streams, and in a page from before, they just go
  const CITE_TAG = /<\/?cite(?:\s+index=\\?"[\d,:\s-]*\\?")?>/g;
  // The reply's program (an openui-lang fence taken off; its citation tokens kept), or null when it isn't one; "" while
  // a first line still streaming may become one
  const openuiSource = (md, final) => {
    const t = md.replace(CITE_TAG, "").trimStart().replace(/^```(?:openui(?:-lang)?)?[ \t]*\n/, "").replace(/\n```\s*$/, "");
    const bare = t.replace(TOKENS, ""), nl = bare.indexOf("\n");
    if (OU_LINE.test(nl < 0 ? bare : bare.slice(0, nl))) return t;
    return !final && nl < 0 && /^(`{1,3}[\w-]*|[A-Za-z_]\w*(\s*(=\s*([A-Z]\w*)?)?)?)$/.test(bare) ? "" : null;
  };
  // A program's string literals, each as fn(text, call) gives it back (call: the component it is an argument of), the
  // rest as it is; a citation token outside a string goes
  function ouStrings(src, fn) {
    let out = "", calls = [], name = "";
    for (let i = 0; i < src.length; i++) {
      const ch = src[i];
      if (ch === '"') {
        let j = i + 1;
        while (j < src.length && src[j] !== '"') j += src[j] === "\\" ? 2 : 1;
        out += '"' + fn(src.slice(i + 1, j), calls[calls.length - 1] || "") + (j < src.length ? '"' : "");
        i = j;
        name = "";
      } else if (ch === OPEN || ch === MEDIA) {
        const end = src.indexOf(ch === OPEN ? CLOSE : MEND, i);
        i = end < 0 ? src.length : end;
      } else {
        if (/\w/.test(ch)) name += ch;
        else if (ch === "(") { calls.push(name); name = ""; }
        else if (ch === ")") { calls.pop(); name = ""; }
        else if (!/\s/.test(ch)) name = "";
        out += ch;
      }
    }
    return out;
  }
  // What the renderer gets: in TextContent's and MarkDownRenderer's Markdown each citation is a link to its source with
  // its title (drawn as the page's chips: template.html .ou a[title]); elsewhere it goes, as a media token does
  const ouCite = (s) => ` [${siteName(s.host).replace(/[[\]"\\]/g, "")}](${safeUrl(s.url).replace(/["()\\\s]/g, encodeURIComponent)} \\"${String(s.title || s.host || "").replace(/["\\]/g, "")}\\")`;
  const openuiResponse = (src, sources) => ouStrings(src, (s, call) => s.replace(/\uE000([\d,]*)\uE001/g, (m, ids) =>
    (["TextContent", "MarkDownRenderer"].includes(call) ? ids.split(",").map((i) => sources[+i]).filter(Boolean).map(ouCite).join("") : ""))
    .replace(/\uE002\d+\uE003/g, ""));
  // A program that drew nothing as Markdown: its strings, one a paragraph, without the short words that pick a look
  // ("info", "grouped"; pure::answer_plain reads it the same), their citation tokens kept for the chips
  const openuiPlain = (src) => {
    const out = [];
    ouStrings(src, (s) => {
      const t = s.replace(/\\(.)/g, (m, c) => ({ n: "\n", t: "\t" }[c] || c));
      if (t.trim() && !/^[a-z][a-z0-9-]{0,13}$/.test(t)) out.push(t);
      return s;
    });
    return out.join("\n\n");
  };
  // A component's props as the program evaluated them (escapes, concatenation, references all done): every "![" in a
  // string is broken by a zero-width space, so Markdown can't make an image of it and a link stays one to click. The same
  // value back when nothing changed (React elements as they are)
  const ouQuiet = (v) => {
    if (typeof v === "string") return v.replace(/!(?=\[)/g, "!\u200b");
    if (Array.isArray(v)) { const a = v.map(ouQuiet); return a.some((x, i) => x !== v[i]) ? a : v; }
    if (!v || Object.getPrototypeOf(v) !== Object.prototype || v.$$typeof) return v;
    const e = Object.entries(v).map(([k, x]) => [k, ouQuiet(x)]);
    return e.some(([k, x]) => x !== v[k]) ? Object.fromEntries(e) : v;
  };
  let openuiReady = null;
  const loadOpenUI = () => openuiReady || (openuiReady = new Promise((resolve, reject) => {
    const css = document.createElement("link");
    css.rel = "stylesheet";
    css.href = "../lib/openui-styles.css";
    document.head.appendChild(css);
    const s = document.createElement("script");
    s.src = "../lib/openui-bundle.min.js";
    s.onload = () => {
      const O = window.__OpenUI, L = O.openuiChatLibrary;
      const components = Object.fromEntries(OPENUI_KEEP.map((n) => {
        const c = L.components[n];
        return [n, { ...c, component: (a) => c.component({ ...a, props: ouQuiet(n === "Card" ? { ...a.props, sources: undefined } : a.props) }) }];
      }));
      resolve({ O, library: { ...L, components } });
      post(`openui:${Math.round(performance.now() - t0)}`);   // its load time, for Rondell's log (once: openuiReady)
    };
    s.onerror = reject;
    const t0 = performance.now();
    document.head.appendChild(s);
  }));
  // Renders a reply's program into its article, again as more streams in (React keeps what didn't change). Once it ends,
  // one that drew nothing goes to fallback with its text (openuiPlain, as Markdown), and its tabs open on the first.
  // False: the reply isn't a program (any OpenUI drawn is taken away)
  function openuiAnswer(article, md, final, sources, fallback) {
    const src = article.plain || root.dataset.openui !== "on" ? null : openuiSource(md, final);
    if (src === null) { dropOpenUI(article); return false; }
    let ou = article.ou;
    if (!ou) {
      article.replaceChildren();
      delete article.blocks;
      const box = document.createElement("div");
      box.className = "ou";
      article.append(box);
      ou = article.ou = { box, root: null, parsed: null };
    }
    if (!src) return true;
    Object.assign(ou, { src: openuiResponse(src, sources || []), final });
    const failed = () => { if (article.ou !== ou) return; dropOpenUI(article); article.plain = true; fallback(openuiPlain(src)); };
    // Its tabs follow the one being written; done, each opens on its first (a press, as Radix's tabs take one)
    const firstTabs = () => ou.box.querySelectorAll("[role=tablist]").forEach((l) => {
      const tab = l.querySelector("[role=tab]");
      if (tab && tab.getAttribute("aria-selected") !== "true") tab.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
    });
    loadOpenUI().then(({ O, library }) => {
      if (article.ou !== ou) return;
      root.setAttribute("data-openui-theme", root.getAttribute("data-theme") === "light" ? "light" : "dark");
      ou.root = ou.root || O.createRoot(ou.box);
      ou.root.render(O.React.createElement(O.Renderer, { response: ou.src, library, isStreaming: !ou.final, onParseResult: (r) => { ou.parsed = r; } }));
      // React commits on its own task, and its parse result comes after: look for up to 30 frames. A program with no
      // root statement (the parser then takes its first one) is no answer either: a small model's, most of it lost
      const rootless = () => ((ou.parsed.meta && ou.parsed.meta.errors) || []).some((e) => e.code === "no-root");
      const drew = (k) => {
        if (article.ou !== ou) return;
        if (ou.parsed && ou.parsed.root && ou.box.innerText.trim()) rootless() ? failed() : firstTabs();
        else if (k) requestAnimationFrame(() => drew(k - 1));
        else failed();
      };
      if (ou.final) requestAnimationFrame(() => drew(30));
    }, () => { if (ou.final) failed(); });
    return true;
  }
  function dropOpenUI(article) {
    const ou = article.ou;
    if (!ou) return;
    if (ou.root) ou.root.unmount();
    ou.box.remove();
    delete article.ou;
  }

  // A diagram's style statements (style, classDef, linkStyle) are CSS that mermaid puts in the page while it lays the
  // diagram out, before anything can clean its SVG: url() that leaves it and image-set() go first (CSS escapes too, which
  // could spell them), on every line that names style, classDef or css anywhere: a lexer may take a statement mid-line,
  // after other whitespace or after "; ", and splits lines on "\n" only (JS's ^ and $ also stop at U+2028); labels on other
  // lines keep their backslashes
  const NO_URL = (css) => css.replace(/\\/g, "").replace(/(?:-webkit-)?image-set\s*\([^)]*\)/gi, "none").replace(/url\s*\(\s*(?!['"]?\s*#)[^)]*\)/gi, "none");
  const quietDiagram = (code) => code.split("\n").map((l) => (/style|classDef|css/i.test(l) ? NO_URL(l) : l)).join("\n");

  // Players: Vimeo (do-not-track) in a frame, video and audio files in the page's own player; nothing loads before the
  // click (the CSP's frame-src and media-src are for after it). A YouTube card opens the video in the browser: YouTube
  // answers an embedded player with its bot check ("Sign in to confirm you're not a bot"), the browser is signed in.
  const VIDEO_FILE = /\.(mp4|webm|mov)$/i, AUDIO_FILE = /\.(mp3|wav|ogg|m4a)$/i;
  function mediaOf(href) {
    let u;
    try { u = new URL(href); } catch { return null; }
    if (!/^https?:$/.test(u.protocol)) return null;
    const host = u.hostname.toLowerCase().replace(/^(www|m)\./, "");
    const yt = host === "youtu.be" ? u.pathname.split("/")[1]
      : /^youtube(-nocookie)?\.com$/.test(host) ? (u.pathname === "/watch" ? u.searchParams.get("v") : (/^\/(?:shorts|embed|live)\/([^/]+)/.exec(u.pathname) || [])[1]) : "";
    if (/^[\w-]{11}$/.test(yt || "")) {
        return { kind: "youtube", name: "YouTube video" };
    }
    const vm = host === "vimeo.com" ? /^\/(\d+)(?:\/([\da-f]+))?\/?$/.exec(u.pathname) : host === "player.vimeo.com" ? /^\/video\/(\d+)/.exec(u.pathname) : null;
    if (vm) {
      const h = vm[2] || u.searchParams.get("h") || "";
      return { kind: "vimeo", name: "Vimeo video", src: `https://player.vimeo.com/video/${vm[1]}?autoplay=1&dnt=1${/^[\da-f]+$/.test(h) ? "&h=" + h : ""}` };
    }
    if (u.protocol !== "https:") return null;
    let name = "";
    try { name = decodeURIComponent(u.pathname.split("/").pop()); } catch { name = u.pathname.split("/").pop(); }
    if (VIDEO_FILE.test(u.pathname)) return { kind: "video", name, src: u.href };
    if (AUDIO_FILE.test(u.pathname)) return { kind: "audio", name, src: u.href };
    return null;
  }
  function mediaCard(a, m) {
    const card = document.createElement("div"), text = a.textContent.trim();
    card.className = "media-card";
    card.dataset.kind = m.kind;
    card.media = m;
    card.innerHTML = `<button type="button" class="mc-play"><span class="mc-icon">${m.kind === "audio" ? audioIcon : playIcon}</span>` +
      `<span class="mc-text"><span class="mc-title"></span><span class="mc-host"></span></span></button>` +
      `<a class="mc-open" target="_blank" rel="noopener noreferrer" title="Open in browser" aria-label="Open in browser">${openIcon}</a>`;
    card.querySelector(".mc-title").textContent = text && text !== a.getAttribute("href") ? text : m.name;
    card.querySelector(".mc-host").textContent = hostOf(a.href);
    card.querySelector(".mc-open").href = a.href;
    return card;
  }
  function play(card) {
    const m = card.media;
    if (m.kind === "youtube") return card.querySelector(".mc-open").click();
    let el;
    if (m.kind === "video" || m.kind === "audio") el = Object.assign(document.createElement(m.kind), { controls: true, autoplay: true, src: m.src });
    else {
      // The player's own origin, never the page's: it can't reach window.ipc (answer.rs takes messages from qs.localhost only)
      el = document.createElement("iframe");
      el.setAttribute("sandbox", "allow-scripts allow-same-origin allow-presentation allow-popups");
      Object.assign(el, { title: card.querySelector(".mc-title").textContent, allow: "autoplay; encrypted-media; picture-in-picture; fullscreen",
        allowFullscreen: true, referrerPolicy: "strict-origin-when-cross-origin", src: m.src });
    }
    card.querySelector(".mc-play").replaceWith(el);
    card.classList.add("playing");
  }

  // A code block as an image (```svg): sanitized with DOMPurify's SVG profile, then drawn by an <img>, where an SVG runs
  // no script and loads nothing
  const svgImage = (text) => {
    const frag = DOMPurify.sanitize(text, { USE_PROFILES: { svg: true, svgFilters: true }, FORBID_TAGS: ["image", "a", "foreignObject", "feImage"], RETURN_DOM_FRAGMENT: true });
    const svg = frag.querySelector("svg");
    if (!svg) return null;
    defuse(frag);
    const img = Object.assign(document.createElement("img"), { className: "svg-view", alt: "SVG image" });
    img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(new XMLSerializer().serializeToString(svg));
    return img;
  };
  // An HTML block's preview: a sandboxed frame (no scripts, forms or popups; an origin of its own) whose own policy
  // loads nothing, not even what the page would after a click
  const PREVIEW_CSP = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:";
  const htmlPreview = (html) => {
    const f = Object.assign(document.createElement("iframe"), { className: "html-view", title: "HTML preview" });
    f.setAttribute("sandbox", "");
    f.srcdoc = `<!doctype html><meta http-equiv="Content-Security-Policy" content="${PREVIEW_CSP}">` +
      DOMPurify.sanitize(html, { WHOLE_DOCUMENT: true, ADD_TAGS: ["style"], FORBID_ATTR: ["srcset"] });
    return f;
  };
  const LANG_EXT = { javascript: "js", typescript: "ts", python: "py", rust: "rs", bash: "sh", shell: "sh", zsh: "sh", powershell: "ps1",
    csharp: "cs", "c#": "cs", "c++": "cpp", ruby: "rb", yaml: "yml", markdown: "md", kotlin: "kt", autohotkey: "ahk", batch: "bat",
    text: "txt", plaintext: "txt", latex: "tex", golang: "go" };
  const extOf = (lang) => LANG_EXT[lang] || (/^[a-z0-9]{1,6}$/.test(lang) ? lang : "txt");

  // An image shown larger, over the page, with Save; Escape or a click closes it
  function lightbox(img) {
    const box = document.createElement("div");
    box.className = "lightbox";
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-label", img.alt || "Image");
    box.innerHTML = `<img alt=""><div class="lb-bar"><button type="button" class="icon-btn lb-save">${fileIcon}<span>Save</span></button>` +
      `<button type="button" class="icon-btn lb-close">Close</button></div>`;
    Object.assign(box.querySelector("img"), { src: img.src, alt: img.alt });
    const close = () => { box.remove(); window.removeEventListener("keydown", key, true); };
    const key = (e) => { if (e.key === "Escape") { e.stopPropagation(); close(); } };
    box.addEventListener("click", (e) => {
      const d = e.target.closest(".lb-save") && parseData(img.src);
      if (d) saveFile(fileName("", d.mime).replace(/^file/, "image"), d.data);
      else close();
    });
    window.addEventListener("keydown", key, true);
    document.body.appendChild(box);
    box.querySelector(".lb-close").focus();
  }

  function copiedMark(t) {
    t.innerHTML = checkIcon;
    t.classList.add("done");
    clearTimeout(t.timer);
    t.timer = setTimeout(() => { t.innerHTML = copyIcon; t.classList.remove("done"); }, 1600);
  }

  // Clicked in an answer: a web image loads, a player starts, a file saves, an image opens larger, a footnote mark
  // shows its note
  app.addEventListener("click", (e) => {
    const t = e.target.closest(".img-ph[data-src], .mc-play, button.file-chip, .pic-copy, .pic-save, .made-act, img.data-img, .fn-ref");
    if (!t || !t.closest(".answer")) return;
    e.preventDefault();   // inside a link ([![image](src)](page)) the click is the image's, not the link's
    if (t.matches(".img-ph")) {
      loaded.add(t.dataset.src);
      t.replaceWith(webImage(t.dataset.src, t.dataset.alt));
    } else if (t.matches(".mc-play")) play(t.closest(".media-card"));
    else if (t.matches(".file-chip, .pic-save")) saveFile(t.file.name, t.file.data);
    else if (t.matches(".made-act")) {
      if (t.file.made) post("made:" + JSON.stringify({ file: pageName, name: t.file.made, act: t.dataset.act }));
      else saveFile(t.file.name, t.file.data);
      if (t.dataset.act === "copy") copiedMark(t);
    } else if (t.matches(".pic-copy")) {
      post("copypic:" + JSON.stringify({ data: t.file.data }));
      copiedMark(t);
    } else if (t.matches("img")) lightbox(t);
    else {
      const note = t.closest(".answer").querySelector(`.footnote[data-fn="${CSS.escape(t.dataset.fn)}"]`);
      if (note) note.scrollIntoView({ block: "nearest", behavior: still.matches ? "auto" : "smooth" });
    }
  });
  // A web image that doesn't load: its chip again, saying so (still a link to the browser)
  document.addEventListener("error", (e) => {
    const a = e.target.parentElement;
    if (e.target.tagName !== "IMG" || !a || !a.classList.contains("img-link")) return;
    a.className = "img-ph";
    a.textContent = `${e.target.alt || "Image"} · ${hostOf(a.href)} · didn't load`;
  }, true);

  const CALLOUT = /^\s*\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*/i;
  // What a streaming block gets as it's drawn (streamBlocks), and a whole answer again in enhance
  function enhanceBlocks(el) {
    el.querySelectorAll("a:not(.cite)").forEach((a) => {
      if (!isLink(a.getAttribute("href"))) { a.removeAttribute("href"); a.removeAttribute("target"); return; }   // inert: plain text
      a.target = "_blank"; a.rel = "noopener noreferrer";
    });
    el.querySelectorAll("table").forEach((t) => {
      if (t.parentElement.classList.contains("table-wrap")) return;
      const wrap = document.createElement("div");
      wrap.className = "table-wrap";
      t.replaceWith(wrap);
      wrap.appendChild(t);
    });
    // "> [!NOTE]" etc. become callouts
    el.querySelectorAll("blockquote").forEach((q) => {
      const first = q.firstElementChild;
      const text = first && first.firstChild && first.firstChild.nodeType === 3 ? first.firstChild : null;
      const m = text && CALLOUT.exec(text.nodeValue);
      if (!m) return;
      const kind = m[1].toLowerCase();
      text.nodeValue = text.nodeValue.replace(CALLOUT, "");
      q.classList.add("callout");
      q.dataset.kind = kind;
      const label = document.createElement("span");
      label.className = "callout-label";
      label.textContent = kind.charAt(0).toUpperCase() + kind.slice(1);
      q.prepend(label);
    });
  }
  function enhance(scope, complete) {
    const mermaidBlocks = [];
    scope.querySelectorAll(".answer").forEach((answer) => {
      if (answer.ou) return;   // React's nodes: an OpenUI answer stays as it drew
      enhanceBlocks(answer);
      if (!complete) return;
      // A YouTube / Vimeo link, or one to a video or audio file: a card under its paragraph or in its list item (in the
      // link's place when the link is all they say) whose player loads only when clicked
      const cards = new Set();
      answer.querySelectorAll("a[href]:not(.cite):not(.img-link)").forEach((a) => {
        const m = mediaOf(a.getAttribute("href"));
        const block = m && !cards.has(m.src) && a.closest("p, li");
        if (!block) return;
        cards.add(m.src);
        const card = mediaCard(a, m);
        const alone = block.textContent.trim() === a.textContent.trim();
        if (alone && block.tagName === "P") block.replaceWith(card);
        else if (alone) a.replaceWith(card);
        else if (block.tagName === "LI") block.appendChild(card);
        else block.after(card);
      });
      answer.querySelectorAll("pre > code").forEach((code) => {
        const lang = ((code.className.match(/language-([\w+#.-]+)/) || [])[1] || "").toLowerCase();
        if (lang === "mermaid") { mermaidBlocks.push(code); return; }
        const pre = code.parentElement, text = code.textContent;
        // An SVG shows as the image it draws, an HTML page can be previewed; the code is a click away
        const svg = lang === "svg" || (lang === "xml" && /^\s*(<\?xml[^>]*>\s*)?<svg[\s>]/i.test(text)) ? svgImage(text) : null;
        const view = svg ? "Code" : lang === "html" ? "Preview" : "";
        const box = document.createElement("div");
        box.className = "code";
        box.innerHTML = `<div class="code-head"><span>${esc(lang || "code")}</span><span class="tools">` +
          (view ? `<button type="button" class="view">${view}</button>` : "") +
          `<button type="button" class="save">Save</button><button type="button" class="copy">Copy</button></span></div>`;
        pre.replaceWith(box);
        box.appendChild(pre);
        box.querySelector(".copy").addEventListener("click", async (ev) => {
          ev.target.textContent = (await copyText(code.textContent)) ? "Copied" : "Select & copy";
          setTimeout(() => (ev.target.textContent = "Copy"), 1500);
        });
        box.querySelector(".save").addEventListener("click", () => saveFile("snippet." + extOf(lang), b64Text(text)));
        if (view) {
          let pane = svg && box.appendChild(svg);
          pre.hidden = !!svg;
          const toggle = box.querySelector(".view");
          toggle.addEventListener("click", () => {
            pane = pane || box.appendChild(htmlPreview(text));
            const toCode = pre.hidden;
            pre.hidden = !toCode;
            pane.hidden = toCode;
            toggle.textContent = !toCode ? "Code" : svg ? "Image" : "Preview";
          });
        }
        if (window.hljs) {
          if (lang && !hljs.getLanguage(lang)) code.className = "";
          hljs.highlightElement(code);
        }
      });
    });

    if (mermaidBlocks.length) {
      loadMermaid().then(() => mermaidBlocks.forEach(async (code) => {
        try {
          const { svg } = await mermaid.render("qs-diagram-" + diagrams++, quietDiagram(code.textContent));
          const div = document.createElement("div");
          div.className = "diagram";
          const frag = DOMPurify.sanitize(svg, { USE_PROFILES: { svg: true, svgFilters: true }, ADD_TAGS: ["foreignObject"], FORBID_TAGS: ["image"], FORBID_ATTR: ["srcset"], RETURN_DOM_FRAGMENT: true });
          // What reaches the page stays as quiet as any inline SVG: no address in its CSS either
          frag.querySelectorAll("style").forEach((s) => { s.textContent = NO_URL(s.textContent).replace(/@import[^;]*;?/gi, ""); });
          defuse(frag);
          div.replaceChildren(frag);
          code.parentElement.replaceWith(div);
        } catch { /* leave the source visible if it doesn't parse */ }
      }), () => {});
    }

    if (!complete) return;
    // (once: an OpenUI answer that drew nothing enhances its turn again, as Markdown)
    scope.querySelectorAll(".copy-answer").forEach((btn) => !btn.wired && (btn.wired = true) && btn.addEventListener("click", async () => {
      const turn = btn.closest("[data-nonce]"), ou = turn.querySelector(".answer > .ou");
      // an OpenUI answer copies as the text it shows, not its program
      const ok = await copyText(ou ? ou.innerText.trim() : markdownOf(copyable.get(turn.dataset.nonce) || {}));
      btn.innerHTML = ok ? `${checkIcon}<span>Copied</span>` : `${copyIcon}<span>Couldn't copy</span>`;
      btn.classList.toggle("done", ok);
      clearTimeout(btn.timer);
      btn.timer = setTimeout(() => { btn.innerHTML = `${copyIcon}<span>Copy</span>`; btn.classList.remove("done"); }, 1600);
    }));
    wireSources(scope);
  }

  function wireSources(scope) {
    scope.querySelectorAll(".sources-btn").forEach((btn) => {
      if (btn.wired) return;
      btn.wired = true;
      const panel = btn.parentElement.nextElementSibling;
      btn.addEventListener("click", () => {
        panel.hidden = !panel.hidden;
        btn.setAttribute("aria-expanded", String(!panel.hidden));
      });
    });
  }

  // The answer as Markdown, with the sources it cites listed after it
  const markdownOf = (t) => {
    const sources = t.sources || [], cited = [...new Set((t.parts || []).flatMap((p) => p.c || []))].map((i) => sources[i]).filter(Boolean);
    const md = (t.parts || []).map((p) => String(p.t || "").replace(TOKENS, "")).join("").trim();
    return cited.length ? md + "\n\nSources:\n" + cited.map((s) => `- [${s.title}](${s.url})`).join("\n") : md;
  };

  // --- Start ------------------------------------------------------------------------------------------------------
  // A pending turn on load: in the panel the worker's pushes come (answer.rs replays what streamed so far once the page
  // says it's ready); without the panel the page checks its file every 2 s, until the worker's deadline has passed.
  const pendingTurn = [current, ...(current.followups || [])].reverse().find(isPending);
  if (pendingTurn && !giveUp(pendingTurn)) {
    if (panelMode) wait(pendingTurn.nonce);
    else poll();
  }
  renderAll();
  follow = gap() <= 2;   // a long page opens at its start
  showToEnd();
  post("stream-ready:" + pageName);

  function poll() {
    if (location.protocol === "file:") { setTimeout(() => location.reload(), 2000); return; }
    const nonce = pendingTurn.nonce;
    const check = async () => {
      let d = null;
      try {
        const html = await (await fetch(location.pathname, { cache: "no-store" })).text();
        const m = /<script type="application\/json" id="qs-data">([\s\S]*?)<\/script>/.exec(html);
        d = m ? JSON.parse(m[1]) : null;
      } catch {}
      const t = d && (d.nonce === nonce ? d : (d.followups || []).find((x) => x.nonce === nonce));
      if (t && !(t === d ? d.kind === "pending" : t.pending)) {
        current = d;
        nonceOf(current);
        (current.followups || []).forEach(nonceOf);
        renderAll();
        return;
      }
      if (!giveUp(turnFor(nonce) || pendingTurn)) setTimeout(check, 2000);
    };
    setTimeout(check, 2000);
  }

  // --- History (index.html) ---------------------------------------------------------------------------------------
  function historyPage() {
    document.title = "Quick Search · History";
    const entries = (data.entries || []).slice();
    // Deleting goes through Rondell (only pages in the answers folder); a plain browser can't delete
    const canDelete = panelMode;
    const PAGE = 100;
    let limit = PAGE;
    const metaOf = (e) => `${esc(e.label)} · ${fmtDate(e.created)} · ` +
      (e.files && e.files.length ? `${esc(e.files.join(", "))} · ` : "") +
      (e.followups ? `${e.followups} ${e.followups === 1 ? "follow-up" : "follow-ups"} · ` : "") +
      (e.error ? (e.error === "Stopped." ? "stopped" : "failed") : `${e.sources || 0} ${e.sources === 1 ? "source" : "sources"}${e.usd === null ? "" : ` · ${usd(e.usd || 0)}`}`);
    // An answer's title (the small model's, else Rondell's short question) and summary; older pages have neither
    const titleOf = (e) => e.title || e.question || "(explain selection)";
    const keyOf = (e) => (e._q = e._q || [e.title, e.summary, e.question, e.label, (e.files || []).join(" "), fmtDate(e.created)].join(" ").toLowerCase());
    app.innerHTML =
      `<div class="h-head"><h1>History</h1><span class="count"></span>` +
      (canDelete && entries.length ? `<span class="clear"><button type="button" class="icon-btn danger ask">Clear all</button></span>` : "") + `</div>` +
      `<input class="filter" type="search" autocomplete="off" placeholder="Search answers…" aria-label="Search answers">` +
      `<ul class="entries"></ul><div class="empty" hidden></div>` +
      `<button type="button" class="icon-btn more" hidden>Show more</button>`;
    const filter = app.querySelector(".filter"), empty = app.querySelector(".empty"), count = app.querySelector(".count");
    const list = app.querySelector(".entries"), more = app.querySelector(".more");
    // Only the first 100 matches are in the page; "Show more" adds the next 100
    const paint = () => {
      const q = filter.value.trim().toLowerCase();
      const shown = entries.filter((e) => !q || keyOf(e).includes(q));
      list.innerHTML = shown.slice(0, limit).map((e) =>
        `<li data-file="${esc(e.file)}">` +
        `<a href="${esc(encodeURI(e.file))}" dir="auto"${e.question ? ` title="${esc(e.question)}"` : ""}>${esc(titleOf(e))}</a>` +
        (canDelete ? `<button type="button" class="icon-btn danger del" aria-label="${esc(`Delete “${titleOf(e)}”`)}" title="Delete">${trashIcon}</button>` : "") +
        (e.summary ? `<div class="sum" dir="auto">${esc(e.summary)}</div>` : "") +
        `<div class="meta">${metaOf(e)}</div></li>`).join("");
      count.textContent = `${entries.length} ${entries.length === 1 ? "answer" : "answers"}`;
      empty.hidden = shown.length > 0;
      empty.textContent = entries.length ? "No answers match." : "No answers yet.";
      more.hidden = shown.length <= limit;
      more.textContent = `Show more (${shown.length - limit})`;
      if (!entries.length) app.querySelector(".clear")?.remove();
    };
    const drop = (files) => files.forEach((f) => { const i = entries.findIndex((e) => e.file === f); if (i >= 0) entries.splice(i, 1); });
    // at: the row whose delete had the focus; it moves to the delete that takes its place (else the one before, else
    // the search box) instead of being lost with the row
    const fade = (lis, files, at) => {
      lis.forEach((li) => li.classList.add("gone"));
      setTimeout(() => {
        drop(files);
        paint();
        const dels = list.querySelectorAll(".del");
        (dels[at] || dels[at - 1] || filter).focus({ preventScroll: true });
      }, 180);
    };
    filter.addEventListener("input", () => { limit = PAGE; paint(); });
    more.addEventListener("click", () => { limit += PAGE; paint(); });
    list.addEventListener("click", (e) => {
      const b = e.target.closest(".del");
      if (!b) return;
      const li = b.closest("li");
      post("delete:" + JSON.stringify({ files: [li.dataset.file] }));
      fade([li], [li.dataset.file], [...list.children].indexOf(li));
    });
    const clear = app.querySelector(".clear");
    if (clear) clear.addEventListener("click", (e) => {
      const b = e.target.closest("button");
      if (!b) return;
      if (b.classList.contains("ask")) {
        const n = entries.length;
        clear.innerHTML = `<span>Delete ${n === 1 ? "this answer" : `all ${n} answers`}?</span>` +
          `<button type="button" class="icon-btn yes">Delete</button><button type="button" class="icon-btn no">Cancel</button>`;
        clear.querySelector(".no").focus();
      } else if (b.classList.contains("yes")) {
        post("delete:" + JSON.stringify({ all: true }));
        fade([...list.querySelectorAll("li")], entries.map((x) => x.file), 0);
      } else {
        clear.innerHTML = `<button type="button" class="icon-btn danger ask">Clear all</button>`;
      }
    });
    paint();
  }
})();
