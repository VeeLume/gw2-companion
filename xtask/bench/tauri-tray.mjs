// Baseline of the gw2-companion Tauri scaffold, sampled from outside.
// The scaffold has no tray; "closed to tray" is what the Tauri template's tray does on close:
// window.hide() (no WebView2 suspend). Hide/show go through the real Tauri window commands
// over CDP, so the build needs the bench config (port 9333 + window hide/show capability).
// usage: node tauri-tray.mjs <exe> [rounds]
import { spawn, execFile } from 'node:child_process';

const exe = process.argv[2];
const rounds = Number(process.argv[3] ?? 3);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const SAMPLE = `Get-CimInstance Win32_Process | ForEach-Object { '{0} {1} {2} {3}' -f $_.ProcessId,$_.ParentProcessId,$_.PrivatePageCount,($_.KernelModeTime+$_.UserModeTime) }`;
const sample = (root) => new Promise((resolve, reject) => {
	execFile('pwsh', ['-NoProfile', '-NonInteractive', '-Command', SAMPLE], { windowsHide: true, maxBuffer: 1 << 24 }, (err, stdout) => {
		if (err) return reject(err);
		const procs = stdout.trim().split(/\r?\n/).map((l) => l.trim().split(' ').map(Number));
		const tree = new Set([root]);
		for (let grew = true; grew; ) { grew = false; for (const [p, q] of procs) if (tree.has(q) && !tree.has(p)) { tree.add(p); grew = true; } }
		let commit = 0, cpu = 0, self = 0;
		for (const [p, , c, t] of procs) if (tree.has(p)) { commit += c; cpu += t; if (p === root) self = c; }
		resolve({ commitMB: commit / 1048576, selfMB: self / 1048576, cpuMs: cpu / 10000, procs: tree.size });
	});
});
const mb = (s) => `${s.commitMB.toFixed(1)} MB (${s.procs} procs, host ${s.selfMB.toFixed(1)} MB)`;
const idleCpu = async (pid) => { const a = await sample(pid); await sleep(6000); const b = await sample(pid); return (b.cpuMs - a.cpuMs).toFixed(0); };

async function connect() {
	let target;
	while (!target) {
		try { target = (await (await fetch('http://127.0.0.1:9333/json')).json()).find((t) => t.type === 'page'); } catch {}
		if (!target) await sleep(20);
	}
	const ws = new WebSocket(target.webSocketDebuggerUrl);
	await new Promise((r) => (ws.onopen = r));
	let id = 0;
	const pending = new Map();
	ws.onmessage = (e) => { const m = JSON.parse(e.data); const p = pending.get(m.id); if (p) { pending.delete(m.id); p(m.result ?? m); } };
	const send = (method, params = {}) => new Promise((resolve) => { const i = ++id; pending.set(i, resolve); ws.send(JSON.stringify({ id: i, method, params })); });
	const evaluate = async (expression) => {
		const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
		if (r.exceptionDetails) throw new Error(JSON.stringify(r.exceptionDetails));
		return r.result.value;
	};
	return { ws, evaluate };
}

const t0 = performance.now();
const child = spawn(exe, [], { windowsHide: true, stdio: 'ignore' });
process.on('exit', () => { try { child.kill(); } catch {} });
try {
	const { ws, evaluate } = await connect();
	// Ready = the dashboard has left its loading state (account card, no-key card or error).
	let state = '';
	for (;;) {
		state = await evaluate(`(() => { const m = document.querySelector('main') ?? document.body;
			if (!location.pathname.startsWith('/dashboard')) return '';
			const card = m.querySelector('.rounded-lg.border'); return card ? card.textContent.trim().slice(0, 40) : ''; })()`).catch(() => '');
		if (state) break;
		await sleep(20);
	}
	const readyMs = performance.now() - t0;
	console.log(`spawn to dashboard ready: ${readyMs.toFixed(0)} ms (${/AP:/.test(state) ? 'account loaded' : 'state: ' + state.replace(/\s+/g, ' ')})`);
	await sleep(6000);
	console.log(`window open (dashboard): ${mb(await sample(child.pid))}`);
	console.log(`  idle cpu over ~6 s: ${await idleCpu(child.pid)} ms`);

	const invoke = (cmd) => evaluate(`window.__TAURI_INTERNALS__.invoke('plugin:window|${cmd}', { label: 'main' }).then(() => true)`);
	for (let i = 1; i <= rounds; i++) {
		await invoke('hide');
		await sleep(5000);
		const at5 = await sample(child.pid);
		await sleep(10000);
		const at15 = await sample(child.pid);
		const cpu = await idleCpu(child.pid);
		// Reopen: show, then wait for a visible document and the next painted frame.
		const reopen = await evaluate(`(async () => { const t = performance.now();
			await window.__TAURI_INTERNALS__.invoke('plugin:window|show', { label: 'main' });
			if (document.visibilityState !== 'visible') await new Promise((r) => document.addEventListener('visibilitychange', r, { once: true }));
			await new Promise(requestAnimationFrame);
			return performance.now() - t; })()`);
		await sleep(3000);
		const open = await sample(child.pid);
		console.log(`cycle ${i}: hidden ${mb(at5)} at 5 s, ${at15.commitMB.toFixed(1)} MB at 15 s, idle cpu ~6 s ${cpu} ms; reopen to frame ${reopen.toFixed(0)} ms -> ${open.commitMB.toFixed(1)} MB`);
	}
	ws.close();
} finally {
	try { child.kill(); } catch {}
	await sleep(1000);
}
process.exit(0);
