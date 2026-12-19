// Contoh API Dynamic Island (Node.js 18+): aktivitas unduhan dengan progress & tombol Batal.
// Jalankan saat island berjalan:  node examples/api/unduh.js
const net = require('net');
const os = require('os');
const readline = require('readline');

const PIPE = `\\\\.\\pipe\\dynamic-island-${process.env.USERNAME || os.userInfo().username}`;

class Island {
  constructor() {
    this.socket = net.connect(PIPE);
    this.nextReq = 1;
    this.waiting = new Map();
    this.onEvent = () => {};
    readline.createInterface({ input: this.socket }).on('line', (line) => {
      const msg = JSON.parse(line);
      if (msg.event) return this.onEvent(msg);
      const pending = this.waiting.get(msg.req);
      if (!pending) return;
      this.waiting.delete(msg.req);
      msg.ok ? pending.resolve(msg.result) : pending.reject(new Error(`${msg.error.code}: ${msg.error.message}`));
    });
  }

  send(op, fields = {}) {
    const req = this.nextReq++;
    return new Promise((resolve, reject) => {
      this.waiting.set(req, { resolve, reject });
      this.socket.write(JSON.stringify({ v: 1, req, op, ...fields }) + '\n');
    });
  }

  close() {
    this.socket.end();
  }
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

(async () => {
  const island = new Island();
  let cancelled = false;
  island.onEvent = (e) => {
    if (e.event === 'action' && e.id === 'unduh-node' && e.button === 'batal') cancelled = true;
  };
  await island.send('subscribe');
  await island.send('activity.start', {
    id: 'unduh-node',
    tint: '#0A84FF',
    priority: 'high',
    compact: { leading: { icon: 'download' }, trailing: { progress: 0 } },
    expanded: {
      leading: { icon: 'download' },
      center: { text: 'Mengunduh', subtitle: 'contoh-node.zip' },
      bottom: { progress: 0, text: '0 MB / 40 MB', buttons: [{ id: 'batal', label: 'Batal' }] },
    },
  });
  for (let i = 1; i <= 20 && !cancelled; i++) {
    await sleep(400);
    const p = i / 20;
    await island.send('activity.update', {
      id: 'unduh-node',
      compact: { trailing: { progress: p } },
      expanded: { bottom: { progress: p, text: `${i * 2} MB / 40 MB` } },
    });
  }
  await island.send('activity.end', { id: 'unduh-node', dismiss_after: cancelled ? 0 : 1 });
  await island.send('alert.show', cancelled
    ? { title: 'Unduhan dibatalkan', icon: 'close', tint: '#FF453A' }
    : { title: 'Unduhan selesai', text: 'contoh-node.zip (40 MB)', icon: 'check', tint: '#34C759' });
  island.close();
})().catch((e) => {
  console.error(e.message);
  process.exit(1);
});
