// The tray cycle of a veelume-shell app, sampled from outside (commit + CPU of the
// whole process tree), mirroring tauri-tray.mjs. Drives the shell's `--control` steps.
// usage: node gpui-tray.mjs <exe> [rounds] [extra args...]
import { spawn, execFile } from 'node:child_process';
import { createInterface } from 'node:readline';

const [exe, roundsArg, ...extra] = process.argv.slice(2);
const rounds = Number(roundsArg ?? 3);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const SAMPLE = `Get-CimInstance Win32_Process | ForEach-Object { '{0} {1} {2} {3}' -f $_.ProcessId,$_.ParentProcessId,$_.PrivatePageCount,($_.KernelModeTime+$_.UserModeTime) }`;
const sample = (root) => new Promise((resolve, reject) => {
	execFile('pwsh', ['-NoProfile', '-NonInteractive', '-Command', SAMPLE], { windowsHide: true, maxBuffer: 1 << 24 }, (err, stdout) => {
		if (err) return reject(err);
		const procs = stdout.trim().split(/\r?\n/).map((l) => l.trim().split(' ').map(Number));
		const tree = new Set([root]);
		for (let grew = true; grew; ) { grew = false; for (const [p, q] of procs) if (tree.has(q) && !tree.has(p)) { tree.add(p); grew = true; } }
		let commit = 0, cpu = 0;
		for (const [p, , c, t] of procs) if (tree.has(p)) { commit += c; cpu += t; }
		resolve({ commitMB: commit / 1048576, cpuMs: cpu / 10000, procs: tree.size });
	});
});
const mb = (s) => `${s.commitMB.toFixed(1)} MB`;
const idleCpu = async (pid) => { const a = await sample(pid); await sleep(6000); const b = await sample(pid); return (b.cpuMs - a.cpuMs).toFixed(0); };

function launch(args) {
	const t0 = performance.now();
	const child = spawn(exe, ['--control', '--test-window', ...args], { windowsHide: true, stdio: ['pipe', 'pipe', 'ignore'] });
	const waiting = [], lines = [];
	createInterface({ input: child.stdout }).on('line', (line) => {
		if (!line.startsWith('[shell] ')) return;
		const body = line.slice(8);
		if (body.startsWith('error')) console.log('  ERROR', body);
		else if (waiting.length) waiting.shift()(body); else lines.push(body);
	});
	const next = () => new Promise((r) => (lines.length ? r(lines.shift()) : waiting.push(r)));
	const step = async (name) => { child.stdin.write(name + '\n'); return Number((await next()).split(' ')[1]); };
	return { child, next, step, t0 };
}

async function run(policy, args) {
	console.log(`\n== ${policy}${args.length ? ' ' + args.join(' ') : ''}`);
	const { child, next, step, t0 } = launch(args);
	await next();
	console.log(`spawn to control ready: ${(performance.now() - t0).toFixed(0)} ms`);
	await step(policy);
	const headless = args.includes('--minimized');
	if (headless) {
		await sleep(5000);
		console.log(`started in the tray: ${mb(await sample(child.pid))}, idle cpu ~6 s: ${await idleCpu(child.pid)} ms`);
		console.log(`first open to first frame: ${await step('open')} ms`);
	}
	await sleep(6000);
	console.log(`window open: ${mb(await sample(child.pid))}, idle cpu ~6 s: ${await idleCpu(child.pid)} ms`);
	for (let i = 1; i <= rounds; i++) {
		const c = await step('close');
		await sleep(5000);
		const at5 = await sample(child.pid);
		await sleep(10000);
		const at15 = await sample(child.pid);
		const cpu = await idleCpu(child.pid);
		const o = await step('open');
		await sleep(3000);
		const open = await sample(child.pid);
		console.log(`cycle ${i}: close ${c} ms; in tray ${mb(at5)} at 5 s, ${mb(at15)} at 15 s, idle cpu ~6 s ${cpu} ms; reopen to frame ${o} ms -> ${mb(open)}`);
	}
	child.stdin.write('quit\n');
	await sleep(1000);
	try { child.kill(); } catch {}
}

const policies = process.env.POLICIES ? process.env.POLICIES.split(',') : ['keep', 'release'];
for (const policy of policies) await run(policy, extra);
if (!process.env.POLICIES) await run('keep', [...extra, '--minimized']);
process.exit(0);
