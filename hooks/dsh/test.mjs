import test from 'node:test';
import assert from 'node:assert/strict';
import { apply, selectFilter } from './index.js';

const raw = 'test one ... ok\n'.repeat(100);
const foreground = () => ({ kind: 'foreground', cwd: '/workspace', exitCode: 1, signal: null, timedOut: false, aborted: false, timeoutMs: 1000, stdout: { text: raw, truncated: false }, stderr: { text: 'test failed\n', truncated: false }, sandbox: { mode: 'read-only', denied: false } });
const output = () => ({ exitCode: 0, signal: null, timedOut: false, aborted: false, stdout: { text: '99 passed; 1 failed\n', truncated: false }, stderr: { text: '', truncated: false } });
function harness({ value = foreground(), decision = { kind: 'accept' }, filterResult = output(), fail = false, abort = false, missingPolicy = false } = {}) {
  const controller = new AbortController();
  if (abort) controller.abort();
  const exec = { name: 'bash', arguments: { command: 'cargo test' }, signal: controller.signal, agent: { session: { cwd: '/workspace' } } };
  const calls = [];
  const policy = { mode: 'read-only', workspaceRoot: '/workspace' };
  let listener;
  const ctx = {
    on(name, callback) { assert.equal(name, 'tools/post-execute'); listener = callback; },
    get(name) { assert.equal(name, 'sandboxPolicy'); return missingPolicy ? undefined : { resolve(request) { assert.equal(request.session, exec.agent.session); return policy; } }; },
    shell: {
      sandboxMode: 'read-only',
      resolve(request) { calls.push(request); return request; },
      async execute() { if (fail) throw new Error('RTK unavailable'); return { result: async () => filterResult }; },
    },
  };
  apply(ctx);
  const result = { isError: false, value, content: [] };
  return { exec, result, calls, policy, controller, decision, run: () => listener(exec, result, async () => decision) };
}

test('routes only compatible simple output formats', () => {
  for (const [command, filter] of [['cargo test', 'cargo-test'], ['cargo test --all', 'cargo-test'], ['pytest -q tests/', 'pytest'], ['ctest --output-on-failure', 'ctest'], ['git diff', 'git-diff'], ['git diff --cached', 'git-diff']]) assert.equal(selectFilter(command), filter, command);
  for (const command of ['git log', 'git status', 'git diff --stat', 'git diff --word-diff', 'cargo test --message-format=json', 'pytest --junitxml=report.xml', 'cd app && cargo test', 'cargo test | head', 'cargo test\ngit status', 'echo $(cargo test)', 'rtk bypass cargo test', 'python -m pytest', undefined]) assert.equal(selectFilter(command), undefined, String(command));
});

test('replaces only stdout and uses enforcing shell with stdin and session policy', async () => {
  const h = harness();
  const before = structuredClone(h.result.value);
  const decision = await h.run();
  assert.equal(h.calls.length, 1);
  assert.equal(h.calls[0].command, 'rtk pipe --filter cargo-test');
  assert.equal(h.calls[0].stdin, raw);
  assert.equal(h.calls[0].sandboxPolicy, h.policy);
  assert.equal(h.calls[0].signal, h.exec.signal);
  assert.equal(h.calls[0].onExpiry, 'kill');
  assert.equal(h.calls[0].timeoutMs, 2000);
  assert.deepEqual(decision.value, { ...before, stdout: { ...before.stdout, text: output().stdout.text } });
  assert.deepEqual(h.result.value, before);
  assert.equal(h.exec.arguments.command, 'cargo test');
});

test('honors post-execution blocks, content and null replacements', async () => {
  for (const decision of [{ kind: 'block', feedback: [] }, { kind: 'accept', content: [] }, { kind: 'accept', content: undefined }, { kind: 'accept', value: null }]) {
    const h = harness({ decision });
    assert.equal(await h.run(), decision);
    assert.equal(h.calls.length, 0);
  }
  const contexts = [{ role: 'user', content: [] }];
  const value = { ...foreground(), exitCode: 42 };
  const h = harness({ decision: { kind: 'accept', value, additionalContexts: contexts } });
  const filtered = await h.run();
  assert.equal(filtered.value.exitCode, 42);
  assert.equal(filtered.additionalContexts, contexts);
});

test('never filters jobs, partial output, cancelled calls or sandbox failures', async () => {
  for (const patch of [{ kind: 'background', jobId: '1' }, { kind: 'promoted', jobId: '2' }, { timedOut: true }, { aborted: true }, { signal: 'SIGTERM' }, { stopped: 'interrupted' }, { stdout: { text: raw, truncated: true } }, { stdout: { text: raw, truncated: false, spillPath: '/tmp/raw' } }, { stdout: { text: 'tiny', truncated: false } }, { stdout: { text: 'x'.repeat(1024 * 1024 + 1), truncated: false } }, { sandbox: { denied: true } }, { sandbox: { runnerFailed: true } }]) {
    const h = harness({ value: { ...foreground(), ...patch } });
    assert.equal(await h.run(), h.decision);
    assert.equal(h.calls.length, 0);
  }
  for (const config of [{ abort: true }, { missingPolicy: true }]) {
    const h = harness(config);
    assert.equal(await h.run(), h.decision);
    assert.equal(h.calls.length, 0);
  }
  const h = harness();
  h.result.isError = true;
  assert.equal(await h.run(), h.decision);
  assert.equal(h.calls.length, 0);
});

test('filter failure or non-shrinking output preserves original result', async () => {
  const results = [{ ...output(), exitCode: 127 }, { ...output(), signal: 'SIGKILL' }, { ...output(), timedOut: true }, { ...output(), aborted: true }, { ...output(), sandbox: { denied: true } }, { ...output(), sandbox: { runnerFailed: true } }, { ...output(), stdout: { text: raw, truncated: false } }, { ...output(), stdout: { text: '', truncated: false } }, { ...output(), stdout: { text: 'short', truncated: true } }, { ...output(), stderr: { text: 'warning', truncated: false } }];
  for (const filterResult of results) {
    const h = harness({ filterResult });
    assert.equal(await h.run(), h.decision);
  }
  const h = harness({ fail: true });
  assert.equal(await h.run(), h.decision);
});

test('pytest preserves help, collection and diagnostics without a completed-run summary', async () => {
  for (const command of ['pytest --help', 'pytest --collect-only', 'pytest --co', 'pytest --fixtures', 'pytest --no-summary', 'pytest -s']) assert.equal(selectFilter(command), undefined, command);
  for (const text of [
    'usage: pytest [options] [file_or_dir] [...]\n'.repeat(20),
    '<Module test_example.py>\n  <Function test_example>\n'.repeat(20),
    'ImportError while loading conftest.py: missing_dependency\n'.repeat(20),
  ]) {
    const h = harness({ value: { ...foreground(), stdout: { text, truncated: false } } });
    h.exec.arguments.command = 'pytest -qq';
    assert.equal(await h.run(), h.decision);
    assert.equal(h.calls.length, 0);
  }
  const text = '================ test session starts ================\ncollected 50 items\n' + 'tests/test_example.py . [ 2%]\n'.repeat(50) + '================ 50 passed in 0.24s ================\n';
  const h = harness({ value: { ...foreground(), exitCode: 0, stdout: { text, truncated: false } }, filterResult: { ...output(), stdout: { text: 'Pytest: 50 passed in 0.24s', truncated: false } } });
  h.exec.arguments.command = 'pytest';
  assert.equal((await h.run()).value.stdout.text, 'Pytest: 50 passed in 0.24s');
  const sentinel = harness({ value: { ...foreground(), stdout: { text, truncated: false } }, filterResult: { ...output(), stdout: { text: 'Pytest: No tests collected', truncated: false } } });
  sentinel.exec.arguments.command = 'pytest';
  assert.equal(await sentinel.run(), sentinel.decision);
});

test('cancellation while filtering discards compressed result', async () => {
  const h = harness();
  Object.defineProperty(h.result.value.stdout, 'text', { get() { h.controller.abort(); return raw; } });
  assert.equal(await h.run(), h.decision);
});
