// Exercise the production Vite bundle on macOS without opening a case on disk.
// Provide a loopback URL served by scripts/validation/webkit-smoke.sh.
import AppKit
import WebKit

final class SmokeTest: NSObject, WKScriptMessageHandler {
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        print(message.body)
        exit((message.body as? String) == "PASS" ? 0 : 1)
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let config = WKWebViewConfiguration()
config.websiteDataStore = .nonPersistent()
let test = SmokeTest()
config.userContentController.add(test, name: "result")
let script = """
const finish = msg => window.webkit.messageHandlers.result.postMessage(msg);
window.addEventListener("error", e => finish(e.message));
window.addEventListener("unhandledrejection", e => finish(String(e.reason)));
const button = (label, selector="button") =>
  [...document.querySelectorAll(selector)].find(b => !b.disabled && b.textContent.trim() === label);
const until = async (ready, action) => {
  for (let i = 0; i < 150; i++) {
    if (ready()) return;
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw Error("Timed out waiting for " + action + ". Visible text: " + document.body.innerText.slice(0, 300));
};
(async () => {
  await until(() => button("New Project"), "first launch");
  button("New Project").click();
  const selector = 'nav[aria-label="Investigation layouts"] button';
  for (const label of ["Browse", "Examine", "Findings", "Report", "Browse"]) {
    await until(() => button(label, selector), label);
    button(label, selector).click();
    await until(() => button(label, selector)?.getAttribute("aria-pressed") === "true", label + " selected");
    if (label === "Report") await until(() => document.body.innerText.includes("No reports yet"), "report history");
  }
  await until(() => button("Help", "nav button"), "help button");
  button("Help", "nav button").click();
  await until(() => document.body.innerText.includes("Getting Started"), "guide");
  finish("PASS");
})().catch(error => finish(String(error)));
"""
config.userContentController.addUserScript(WKUserScript(source: script, injectionTime: .atDocumentStart, forMainFrameOnly: true))
let view = WKWebView(frame: NSRect(x: 0, y: 0, width: 1280, height: 900), configuration: config)
guard let url = URL(string: CommandLine.arguments[1]), url.host == "127.0.0.1" else { exit(2) }
view.load(URLRequest(url: url))
DispatchQueue.main.asyncAfter(deadline: .now() + 65) {
    print("No WebKit result received")
    exit(1)
}
app.run()
