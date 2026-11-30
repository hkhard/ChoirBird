// GET /j/:invite: a small accessible page. The token stays in the URL fragment (never sent to the server).

export function joinPage(publicUrl: string, inviteId: string): string {
  const server = publicUrl.replace(/\/+$/, "");
  const cfg = JSON.stringify({ server, invite: inviteId }).replace(/</g, "\\u003c");
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<title>Join your choir in ChoirBird</title>
<style>
  :root { color-scheme: light dark; --accent: #B83E26; --accent-ink: #fff; }
  @media (prefers-color-scheme: dark) { :root { --accent: #FF7A5C; --accent-ink: #1a0d0a; } }
  body { font: 1rem/1.5 system-ui, sans-serif; max-width: 36rem; margin: 2rem auto; padding: 0 1rem; }
  a.button, button { display: inline-block; min-height: 2.75rem; padding: 0.6rem 1.2rem; border-radius: 0.5rem;
    font: inherit; border: 0.125rem solid var(--accent); text-decoration: none; cursor: pointer; }
  a.button { background: var(--accent); color: var(--accent-ink); }
  button { background: transparent; color: inherit; }
  a:focus-visible, button:focus-visible { outline: 0.1875rem solid var(--accent); outline-offset: 0.1875rem; }
  code { word-break: break-all; }
</style>
</head>
<body>
<main>
<h1>Join your choir in ChoirBird</h1>
<p id="intro">Your conductor invited you. Open this invitation in the ChoirBird app. It will then ask for your password or the rehearsal code.</p>
<p><a class="button" id="open" href="#">Open in ChoirBird</a></p>
<p>If the button does not work, copy the link and paste it in ChoirBird under About, Choir, Join.</p>
<p><code id="link"></code></p>
<p><button type="button" id="copy">Copy the link</button></p>
<p id="status" role="status" aria-live="polite"></p>
</main>
<script>
(function () {
  var cfg = ${cfg};
  var token = location.hash.replace(/^#/, "");
  var status = document.getElementById("status");
  if (!/^[A-Za-z0-9_-]{20,100}$/.test(token)) {
    document.getElementById("open").removeAttribute("href");
    document.getElementById("open").setAttribute("aria-disabled", "true");
    status.textContent = "This link is incomplete. Open the whole link from the email.";
    return;
  }
  var app = "choirbird://join?server=" + encodeURIComponent(cfg.server) +
    "&invite=" + encodeURIComponent(cfg.invite) + "&token=" + encodeURIComponent(token);
  var web = cfg.server + "/j/" + cfg.invite + "#" + token;
  document.getElementById("open").setAttribute("href", app);
  document.getElementById("link").textContent = web;
  document.getElementById("copy").addEventListener("click", function () {
    var done = function () { status.textContent = "Link copied."; };
    if (navigator.clipboard) navigator.clipboard.writeText(web).then(done, function () {
      status.textContent = "Could not copy. Select the link and copy it.";
    });
  });
})();
</script>
</body>
</html>
`;
}
