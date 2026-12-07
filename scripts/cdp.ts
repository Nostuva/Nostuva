const usage = `usage: bun scripts/cdp.ts <command> [arg]
  eval '<js>'     evaluate JS in the page (awaits promises, prints JSON result)
  type '<text>'   insert text at the focused element (real input events; works with Tiptap)
screenshots: use adb exec-out screencap (CDP Page.captureScreenshot hangs on the Android WebView)
env CDP_URL (default http://127.0.0.1:9222), e.g. an adb-forwarded Android WebView`;

const [command, arg] = process.argv.slice(2);
if (!command || !arg) {
	console.error(usage);
	process.exit(2);
}

const base = process.env.CDP_URL ?? "http://127.0.0.1:9222";
const targets: { type: string; url: string; webSocketDebuggerUrl: string }[] = await (await fetch(`${base}/json`)).json();
const page = targets.find((t) => t.type === "page");
if (!page) throw new Error(`no page target at ${base}/json`);

const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
	ws.onopen = resolve;
	ws.onerror = reject;
});

let nextId = 0;
function send(method: string, params: object = {}): Promise<any> {
	const id = ++nextId;
	ws.send(JSON.stringify({ id, method, params }));
	return new Promise((resolve, reject) => {
		ws.addEventListener("message", function onMessage(event) {
			const message = JSON.parse(String(event.data));
			if (message.id !== id) return;
			ws.removeEventListener("message", onMessage);
			message.error ? reject(new Error(message.error.message)) : resolve(message.result);
		});
	});
}

if (command === "eval") {
	const { result, exceptionDetails } = await send("Runtime.evaluate", {
		expression: arg,
		awaitPromise: true,
		returnByValue: true,
	});
	if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
	console.log(JSON.stringify(result.value, null, 2));
} else if (command === "type") {
	await send("Input.insertText", { text: arg });
} else {
	console.error(usage);
	process.exit(2);
}
ws.close();
