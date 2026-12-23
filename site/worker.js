// Serves the files in public/, over https only, and knows where the files of
// the latest release are: /download/macos leads to the zip for macOS.
const REPOSITORY = "airstrike/canard";
const RELEASES = `https://github.com/${REPOSITORY}/releases`;

// How the names of the files end that .github/workflows/release.yml and
// scripts/release-macos.sh make.
const CHOICES = {
  "macos": "macos-arm64.zip",
  "windows": "windows-x86_64.zip",
  "linux-x86_64": "linux-x86_64.AppImage",
  "linux-aarch64": "linux-aarch64.AppImage",
  "linux-x86_64-tar": "linux-x86_64.tar.gz",
  "linux-aarch64-tar": "linux-aarch64.tar.gz",
};

// GitHub is asked again after this many seconds.
const FRESH = 5 * 60;
const FRESH_AFTER_FAILURE = 60;
// An answer is kept for longer than it is fresh, for when GitHub has none.
const KEPT = 24 * 60 * 60;

export default {
  async fetch(request, env, context) {
    const url = new URL(request.url);
    if (url.protocol === "http:") {
      url.protocol = "https:";
      return Response.redirect(url.href, 301);
    }
    const choice = url.pathname.match(/^\/download\/([a-z0-9_-]+)$/)?.[1];
    if (choice && Object.hasOwn(CHOICES, choice) && ["GET", "HEAD"].includes(request.method)) {
      const files = await latest(url.origin, context).catch(() => ({}));
      return new Response(null, {
        status: 302,
        headers: { "Location": files[choice] ?? `${RELEASES}/latest`, "Cache-Control": "public, max-age=60" },
      });
    }
    return env.ASSETS.fetch(request);
  },
};

// The addresses of the files of the latest release, by choice.
async function latest(origin, context) {
  const key = `${origin}/download/`;
  const kept = await (await caches.default.match(key))?.json();
  if (kept && Date.now() < kept.until) return kept.files;

  let files = kept?.files ?? {};
  let fresh = FRESH_AFTER_FAILURE;
  try {
    // This leads to the page of the release, which has the version in its
    // address. GitHub's API says more, but limits how often an address may ask,
    // and many sites at Cloudflare share theirs. Nothing about the visitor is
    // in this request.
    const answer = await fetch(`${RELEASES}/latest`, {
      method: "HEAD",
      redirect: "manual",
      headers: { "User-Agent": "canard.airstrike.fyi" },
      signal: AbortSignal.timeout(5000),
    });
    const page = answer.headers.get("Location") ?? "";
    const version = page.startsWith(`${RELEASES}/tag/v`) && page.slice(`${RELEASES}/tag/v`.length);
    if (version && /^\d+\.\d+\.\d+$/.test(version)) {
      files = name(version);
      fresh = FRESH;
    } else if (page === RELEASES) {
      // There is no release, or no longer one.
      files = {};
    }
  } catch {
    // What is kept is still the best answer.
  }
  const entry = Response.json(
    { files, until: Date.now() + fresh * 1000 },
    { headers: { "Cache-Control": `public, max-age=${KEPT}` } },
  );
  context.waitUntil(caches.default.put(key, entry));
  return files;
}

// Every release has all of these files.
function name(version) {
  const start = `${RELEASES}/download/v${version}/Canard-${version}-`;
  return Object.fromEntries(Object.entries(CHOICES).map(([choice, end]) => [choice, start + end]));
}
