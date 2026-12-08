// Apache-2.0. DSH post-execution output adapter; never rewrites a tool call.
export const inject = ['shell'];
const MAX_BYTES = 1024 * 1024;
const MIN_BYTES = 256;

// Deliberately accept only simple commands whose output format matches a pipe
// filter. Shell programs, pipelines, wrappers, JSON and custom formats pass through.
export function selectFilter(command) {
  if (typeof command !== 'string' || /[^\w ./:@%+=,-]/u.test(command)) return undefined;
  const words = command.trim().split(/\s+/u);
  if (words.some(word => /(?:json|xml|junit|porcelain|--oneline|--stat)/u.test(word) || /^--(?:format|output|help|list|no-run)(?:=|$)/u.test(word) || word === '-h')) return undefined;
  const [bin, sub] = words;
  if (bin === 'cargo' && sub === 'test') return 'cargo-test';
  if (bin === 'pytest' && !words.some(word => /^(?:--collect-only|--co|--fixtures(?:-per-test)?|--no-summary|--capture(?:=|$)|-s$)/u.test(word))) return 'pytest';
  if (bin === 'ctest') return 'ctest';
  if (bin === 'git' && sub === 'diff' && words.slice(2).every(word => ['--cached', '--staged'].includes(word))) return 'git-diff';
  return undefined;
}

export function apply(ctx) {
  ctx.on('tools/post-execute', async (exec, result, next) => {
    // Honor earlier/later result policy, including blocks and content replacements.
    const decision = await next();
    if (decision.kind !== 'accept' || Object.hasOwn(decision, 'content') || result.isError || exec.name !== 'bash' || exec.signal.aborted) return decision;
    const value = decision.value !== undefined ? decision.value : result.value;
    const filter = selectFilter(exec.arguments?.command);
    if (!filter || value?.kind !== 'foreground' || value.timedOut || value.aborted || value.signal !== null || value.stopped !== undefined || value.sandbox?.denied || value.sandbox?.runnerFailed) return decision;
    const stream = value.stdout;
    if (typeof stream?.text !== 'string' || stream.truncated || stream.spillPath !== undefined) return decision;
    const bytes = Buffer.byteLength(stream.text);
    if (bytes < MIN_BYTES || bytes > MAX_BYTES) return decision;
    // The pytest pipe parser emits a no-tests sentinel for unrecognized output.
    // Require an actual completed-run summary before allowing it to replace stdout.
    if (filter === 'pytest' && !stream.text.split(/\r?\n/u).some(line => /^(?:=+\s*)?\d+ (?:passed|failed|skipped|xfailed|xpassed|errors?)(?:, \d+ [^,\r\n=]+)* in \d+(?:\.\d+)?(?:s| seconds)(?: \((?:\d+ days?, )?\d+:\d{2}:\d{2}\))?(?:\s*=+)?$/u.test(line.trim()))) return decision;
    try {
      // Use the same enforcing shell service and standing session policy. Never
      // inherit a one-shot escalation or launch the user's command a second time.
      const policy = ctx.get('sandboxPolicy');
      if (ctx.shell.sandboxMode !== undefined && policy === undefined) return decision;
      const sandboxPolicy = policy?.resolve(exec.agent ? { session: exec.agent.session } : {});
      const spec = ctx.shell.resolve({
        command: `rtk pipe --filter ${filter}`,
        workdir: value.cwd,
        stdin: stream.text,
        timeoutMs: 2000,
        onExpiry: 'kill',
        stdoutMaxBytes: MAX_BYTES,
        signal: exec.signal,
        ...(sandboxPolicy ? { sandboxPolicy } : {}),
      });
      const process = await ctx.shell.execute(spec);
      const filtered = await process.result();
      const text = filtered.stdout.text;
      if (exec.signal.aborted || filtered.exitCode !== 0 || filtered.signal !== null || filtered.timedOut || filtered.aborted || filtered.sandbox?.denied || filtered.sandbox?.runnerFailed || filtered.stdout.truncated || filtered.stderr.text.length > 0 || text.trim().length === 0 || (filter === 'pytest' && text.trim() === 'Pytest: No tests collected') || Buffer.byteLength(text) >= bytes) return decision;
      // Returning a value lets DSH re-render its own output contract and retain
      // stderr, exit code, sandbox notices and other metadata in the durable log.
      return { ...decision, value: { ...value, stdout: { ...stream, text } } };
    } catch {
      return decision;
    }
  });
}
