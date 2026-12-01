// COND-16: the sign-in mail, sent with Cloudflare Email Service (the
// send_email binding EMAIL) from no-reply@nikielhard.se. With MAIL_TEST set
// (tests only) the message goes to KV under "test-mail:<to>" instead.

export const MAIL_FROM = "no-reply@nikielhard.se";

export interface MailEnv {
  EMAIL?: { send(m: { to: string; from: string | { email: string; name?: string }; subject: string; text: string; html?: string }): Promise<unknown> };
  MAIL_TEST?: string;
  BUNDLES_KV?: KVNamespace;
}

export interface Mail {
  to: string;
  subject: string;
  text: string;
  html: string;
}

const esc = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/** The sign-in mail in Swedish or English: the link and the same code. */
export function signInMail(to: string, link: string, code: string, lang: "sv" | "en"): Mail {
  const sv = lang === "sv";
  const subject = sv ? `Logga in i ConductorBird: ${code}` : `Sign in to ConductorBird: ${code}`;
  const lines = sv
    ? [
        "Hej!",
        "",
        "Öppna länken på den Mac där du vill logga in i ConductorBird:",
        link,
        "",
        `Eller skriv koden ${code} i ConductorBird under Inställningar, Konto.`,
        "",
        "Länken och koden gäller i 15 minuter och kan bara användas en gång.",
        "Bad du inte om det här kan du strunta i mejlet. Ingen loggas in utan länken eller koden.",
        "",
        "ConductorBird",
      ]
    : [
        "Hello,",
        "",
        "Open this link on the Mac where you want to sign in to ConductorBird:",
        link,
        "",
        `Or type the code ${code} in ConductorBird under Settings, Account.`,
        "",
        "The link and the code work for 15 minutes, once.",
        "If you did not ask for this, ignore this mail. Nobody is signed in without the link or the code.",
        "",
        "ConductorBird",
      ];
  const text = lines.join("\n");
  const button = sv ? "Logga in i ConductorBird" : "Sign in to ConductorBird";
  const html = `<!doctype html><html lang="${lang}"><body style="font:16px/1.5 system-ui,sans-serif;max-width:36rem">
<p>${esc(lines[0])}</p>
<p>${esc(lines[2])}</p>
<p><a href="${esc(link)}" style="display:inline-block;padding:10px 18px;background:#B83E26;color:#fff;border-radius:8px;text-decoration:none">${esc(button)}</a></p>
<p>${esc(lines[5])}</p>
<p style="font-size:28px;letter-spacing:6px;font-family:ui-monospace,monospace"><b>${esc(code)}</b></p>
<p>${esc(lines[7])} ${esc(lines[8])}</p>
<p>ConductorBird</p>
</body></html>`;
  return { to, subject, text, html };
}

/** Send, or keep it in KV for the tests. Errors are logged, never shown:
 *  the answer to "send me a link" must not depend on the address. */
export async function sendMail(env: MailEnv, m: Mail): Promise<boolean> {
  if (env.MAIL_TEST) {
    await env.BUNDLES_KV?.put(`test-mail:${m.to}`, JSON.stringify(m));
    return true;
  }
  if (!env.EMAIL) {
    console.error("mail: no EMAIL binding");
    return false;
  }
  try {
    await env.EMAIL.send({ to: m.to, from: { email: MAIL_FROM, name: "ConductorBird" }, subject: m.subject, text: m.text, html: m.html });
    return true;
  } catch (e) {
    const x = e as { code?: string; message?: string };
    console.error(`mail: ${x.code ?? ""} ${x.message ?? String(e)}`);
    return false;
  }
}
