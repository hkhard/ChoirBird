// GET /j/:invite: a small accessible page. The token stays in the URL fragment (never sent to the server).

const APP_STORE = "https://apps.apple.com/app/id6838501075";
const PLAY = "https://play.google.com/store/apps/details?id=se.nikielhard.choirbird";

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
<p id="intro">Your conductor invited you. You join in the ChoirBird app with the invitation code from the email and your password or the rehearsal code.</p>
<h2>1. Get ChoirBird</h2>
<p>If ChoirBird is not on this device yet, install it first (free):</p>
<ul>
<li><a href="${APP_STORE}">ChoirBird on the App Store</a> (iPad, iPhone, Mac)</li>
<li><a href="${PLAY}">ChoirBird on Google Play</a> (Android)</li>
</ul>
<h2>2. Join</h2>
<p id="openrow" hidden><a class="button" id="open" href="#">Open in ChoirBird</a></p>
<p>ChoirBird opens with the invitation filled in. Then type the password the conductor gave you, or the rehearsal code shown at rehearsal.</p>
<p>If nothing happens:</p>
<p>Open ChoirBird, tap <strong>Choir</strong> at the top, and type the <strong>invitation code</strong> from the email (like KQ7M-2XPA). Then type the password the conductor gave you, or the rehearsal code shown at rehearsal.</p>
<p>You can also paste this whole link instead of the code:</p>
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
    status.textContent = "This link is incomplete. Open the whole link from the email.";
    return;
  }
  var web = cfg.server + "/j/" + cfg.invite + "#" + token;
  document.getElementById("link").textContent = web;
  document.getElementById("open").href = "choirbird://join?server=" + encodeURIComponent(cfg.server) +
    "&invite=" + encodeURIComponent(cfg.invite) + "&token=" + encodeURIComponent(token);
  document.getElementById("openrow").hidden = false;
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

// COND-11 GET /p#<pass>: the page behind the rehearsal QR code. The pass stays
// in the fragment; the page only hands it to the app.
export function passPage(publicUrl: string): string {
  const server = publicUrl.replace(/\/+$/, "");
  const cfg = JSON.stringify({ server }).replace(/</g, "\\u003c");
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<title>Join the choir in ChoirBird</title>
<style>
  :root { color-scheme: light dark; --accent: #B83E26; --accent-ink: #fff; }
  @media (prefers-color-scheme: dark) { :root { --accent: #FF7A5C; --accent-ink: #1a0d0a; } }
  body { font: 1rem/1.5 system-ui, sans-serif; max-width: 36rem; margin: 2rem auto; padding: 0 1rem; }
  a.button { display: inline-block; min-height: 2.75rem; padding: 0.6rem 1.2rem; border-radius: 0.5rem;
    background: var(--accent); color: var(--accent-ink); text-decoration: none; }
  a:focus-visible { outline: 0.1875rem solid var(--accent); outline-offset: 0.1875rem; }
</style>
</head>
<body>
<main>
<h1>Join the choir in ChoirBird</h1>
<p>You scanned the code your conductor shows at rehearsal. It works for a few minutes.</p>
<h2>1. Get ChoirBird</h2>
<p>If ChoirBird is not on this device yet, install it first (free), then scan the code again:</p>
<ul>
<li><a href="${APP_STORE}">ChoirBird on the App Store</a> (iPad, iPhone, Mac)</li>
<li><a href="${PLAY}">ChoirBird on Google Play</a> (Android)</li>
</ul>
<h2>2. Join</h2>
<p id="openrow" hidden><a class="button" id="open" href="#">Open in ChoirBird</a></p>
<p>ChoirBird asks for your name and part, and you are in the choir.</p>
<p id="status" role="status" aria-live="polite"></p>
</main>
<script>
(function () {
  var cfg = ${cfg};
  var pass = location.hash.replace(/^#/, "");
  if (!/^v1\\.[A-Za-z0-9_-]+\\.\\d+\\.[A-Za-z0-9_-]+$/.test(pass)) {
    document.getElementById("status").textContent = "This code is incomplete. Scan it again.";
    return;
  }
  document.getElementById("open").href = "choirbird://pass?server=" + encodeURIComponent(cfg.server) +
    "&pass=" + encodeURIComponent(pass);
  document.getElementById("openrow").hidden = false;
})();
</script>
</body>
</html>
`;
}

// COND-15: the pages Stripe Checkout and the customer portal return to.
const CHECKOUT_TEXT = {
  en: {
    done: ["Thank you!", "Your ConductorBird plan is paid. Go back to ChoirBird: the plan shows under Settings, Account and plan within a minute."],
    cancel: ["No payment made", "You left the checkout. Nothing was paid. Go back to ChoirBird to try again."],
    return: ["All set", "Go back to ChoirBird. Changes to your plan show under Settings, Account and plan within a minute."],
  },
  sv: {
    done: ["Tack!", "Din ConductorBird-plan är betald. Gå tillbaka till ChoirBird: planen syns under Inställningar, Konto och plan inom en minut."],
    cancel: ["Ingen betalning gjord", "Du lämnade kassan. Inget betalades. Gå tillbaka till ChoirBird för att försöka igen."],
    return: ["Klart", "Gå tillbaka till ChoirBird. Ändringar i din plan syns under Inställningar, Konto och plan inom en minut."],
  },
} as const;

const STYLE = `
  :root { color-scheme: light dark; --accent: #B83E26; --accent-ink: #fff; }
  @media (prefers-color-scheme: dark) { :root { --accent: #FF7A5C; --accent-ink: #1a0d0a; } }
  body { font: 1rem/1.5 system-ui, sans-serif; max-width: 36rem; margin: 2rem auto; padding: 0 1rem; }
  a.button { display: inline-block; min-height: 2.75rem; padding: 0.6rem 1.2rem; border-radius: 0.5rem;
    background: var(--accent); color: var(--accent-ink); text-decoration: none; }
  a:focus-visible { outline: 0.1875rem solid var(--accent); outline-offset: 0.1875rem; }`;

const escHtml = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

const BUYER_TEXT = {
  en: {
    open: "Open in ConductorBird",
    signIn: (email: string) => `Sign in to ConductorBird as ${email} on this Mac:`,
    later: "The button works once, for 15 minutes. We also mailed you the same link and a code.",
    mailed: (email: string) => `We mailed a sign-in link and a code to ${email}. Open it on your Mac, or type the code in ConductorBird under Settings, Account.`,
  },
  sv: {
    open: "Öppna i ConductorBird",
    signIn: (email: string) => `Logga in i ConductorBird som ${email} på den här Macen:`,
    later: "Knappen fungerar en gång, i 15 minuter. Vi har också mejlat samma länk och en kod.",
    mailed: (email: string) => `Vi har mejlat en inloggningslänk och en kod till ${email}. Öppna den på din Mac, eller skriv koden i ConductorBird under Inställningar, Konto.`,
  },
} as const;

/** COND-16: GET /a#<token>: the sign-in link from the mail. The token stays
 *  in the fragment; the page only hands it to ConductorBird. */
export function signInPage(publicUrl: string, lang: "sv" | "en"): string {
  const server = publicUrl.replace(/\/+$/, "");
  const sv = lang === "sv";
  const cfg = JSON.stringify({ server, bad: sv ? "Länken är ofullständig. Öppna hela länken från mejlet." : "This link is incomplete. Open the whole link from the mail." }).replace(/</g, "\\u003c");
  return `<!doctype html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<title>${sv ? "Logga in i ConductorBird" : "Sign in to ConductorBird"}</title>
<style>${STYLE}</style>
</head>
<body>
<main>
<h1>${sv ? "Logga in i ConductorBird" : "Sign in to ConductorBird"}</h1>
<p id="openrow" hidden><a class="button" id="open" href="#">${BUYER_TEXT[lang].open}</a></p>
<p>${
    sv
      ? "Öppnas inte ConductorBird? Skriv sexsiffriga koden från mejlet i ConductorBird under Inställningar, Konto. Länken och koden gäller en gång, i 15 minuter."
      : "ConductorBird does not open? Type the 6-digit code from the mail in ConductorBird under Settings, Account. The link and the code work once, for 15 minutes."
  }</p>
<p id="status" role="status" aria-live="polite"></p>
</main>
<script>
(function () {
  var cfg = ${cfg};
  var token = location.hash.replace(/^#/, "");
  if (!/^[A-Za-z0-9_-]{20,100}$/.test(token)) {
    document.getElementById("status").textContent = cfg.bad;
    return;
  }
  var app = "conductorbird://signin?server=" + encodeURIComponent(cfg.server) + "&t=" + encodeURIComponent(token);
  document.getElementById("open").href = app;
  document.getElementById("openrow").hidden = false;
  location.href = app;
})();
</script>
</body>
</html>
`;
}

export function checkoutPage(
  kind: "done" | "cancel" | "return",
  lang: "sv" | "en",
  signIn: { email: string; app: string | null } | null = null,
): string {
  const [title, text] = CHECKOUT_TEXT[lang][kind];
  // COND-16: a buyer without an account is signed in from here.
  const t = BUYER_TEXT[lang];
  const buyer = !signIn
    ? ""
    : signIn.app
      ? `<p>${escHtml(t.signIn(signIn.email))}</p>
<p><a class="button" href="${escHtml(signIn.app)}">${t.open}</a></p>
<p>${t.later}</p>`
      : `<p>${escHtml(t.mailed(signIn.email))}</p>`;
  return `<!doctype html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<title>${title} · ChoirBird</title>
<style>${STYLE}</style>
</head>
<body>
<main>
<h1>${title}</h1>
<p>${text}</p>
${buyer}
</main>
</body>
</html>
`;
}
