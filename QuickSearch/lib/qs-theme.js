// Runs before the page paints (template.html's head): "system" (or an unfilled mark) follows the OS theme
(function () {
  var d = document.documentElement;
  if (!/^(light|dark)$/.test(d.getAttribute("data-theme") || ""))
    d.setAttribute("data-theme", window.matchMedia && matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark");
})();
