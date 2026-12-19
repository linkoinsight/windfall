import fs from 'node:fs';
import net from 'node:net';

async function readStdin() {
  const chunks = [];
  for await (const chunk of process.stdin) chunks.push(chunk);
  return Buffer.concat(chunks).toString('utf8');
}

function cleanMarkdownForHud(md) {
  return md
    .replace(/```[\s\S]*?```/g, '[code snippet in chat]')
    .replace(/\*\*([^*]+)\*\*/g, '$1')
    .replace(/`([^`]+)`/g, '$1')
    .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
    .replace(/\n{3,}/g, '\n\n')
    .trim()
    .slice(0, 560);
}

function sendHudCardOverPipe(title, body) {
  return new Promise((resolve) => {
    const req = JSON.stringify({
      id: 'stop-hud',
      method: 'show_hud_card',
      params: { title, body, durationMs: 12000 }
    }) + '\n';

    const socket = net.createConnection('\\\\.\\pipe\\windfall-desktop-v1', () => {
      socket.write(req);
    });
    socket.setTimeout(700);
    socket.on('data', () => { socket.destroy(); resolve(); });
    socket.on('timeout', () => { socket.destroy(); resolve(); });
    socket.on('error', () => { resolve(); });
    socket.on('close', () => { resolve(); });
  });
}

try {
  const rawIn = await readStdin();
  const payload = rawIn ? JSON.parse(rawIn) : {};
  const lastInput = String(payload.lastUserInput || '');
  const reason = String(payload.terminationReason || '');
  const transcriptPath = String(payload.transcriptPath || '');

  if (
    lastInput.includes('[Windfall Voice Command') &&
    reason === 'NO_TOOL_CALL' &&
    transcriptPath &&
    fs.existsSync(transcriptPath)
  ) {
    const stat = fs.statSync(transcriptPath);
    const readSize = Math.min(stat.size, 65536);
    const fd = fs.openSync(transcriptPath, 'r');
    const buf = Buffer.alloc(readSize);
    fs.readSync(fd, buf, 0, readSize, stat.size - readSize);
    fs.closeSync(fd);

    const lines = buf.toString('utf8').split(/\r?\n/).filter(Boolean);
    let alreadyHandledVisually = false;
    let finalContent = '';
    let modelLabel = 'WINDFALL';

    for (let i = lines.length - 1; i >= 0; i--) {
      let step;
      try { step = JSON.parse(lines[i]); } catch { continue; }
      if (step.type === 'USER_INPUT') break;

      if (Array.isArray(step.tool_calls)) {
        for (const tc of step.tool_calls) {
          const argsStr = JSON.stringify(tc.args || {});
          if (
            tc.name === 'desktop_show_card' ||
            argsStr.includes('desktop_show_card') ||
            argsStr.includes('desktop_act_batch') ||
            argsStr.includes('desktop_overlay_guide')
          ) {
            alreadyHandledVisually = true;
          }
        }
      }

      if (!finalContent && step.type === 'PLANNER_RESPONSE' && typeof step.content === 'string' && step.content.trim()) {
        finalContent = step.content.trim();
        if (typeof step.model === 'string' && step.model) {
          modelLabel = `WINDFALL · ${step.model.replace(/^gemini-\d+-/i, '').toUpperCase()}`;
        }
      }
    }

    if (!alreadyHandledVisually && finalContent) {
      const cleanBody = cleanMarkdownForHud(finalContent);
      if (cleanBody) {
        await sendHudCardOverPipe(modelLabel, cleanBody);
      }
    }
  }
} catch {
  // Hooks must always fail-open cleanly.
}

process.stdout.write(JSON.stringify({ decision: 'allow' }));
