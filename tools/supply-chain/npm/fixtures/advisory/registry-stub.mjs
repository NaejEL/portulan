// A registry stub that answers npm audit with one synthetic advisory, or with nothing.
//   node registry-stub.mjs PORT advisory|empty
// It listens on loopback only and is used inside a container with no network.
import http from 'node:http';

const port = Number(process.argv[2] ?? 4873);
const mode = process.argv[3] ?? 'empty';
const advisory = {
  id: 1000001,
  url: 'https://advisories.example/1000001',
  title: 'Synthetic advisory for the supply-chain check',
  severity: 'low',
  vulnerable_versions: '<2.0.0',
  cwe: [],
  cvss: { score: 0, vectorString: null },
};

http
  .createServer((req, res) => {
    req.resume();
    req.on('end', () => {
      const path = req.url ?? '';
      const send = (obj) => {
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(JSON.stringify(obj));
      };
      if (req.method === 'POST' && path.endsWith('/security/advisories/bulk')) {
        return send(mode === 'advisory' ? { 'fixture-vulnerable': [advisory] } : {});
      }
      if (req.method === 'POST' && path.includes('/security/audits')) {
        // legacy endpoint
        return send(
          mode === 'advisory'
            ? {
                actions: [],
                advisories: {
                  1000001: {
                    id: 1000001, module_name: 'fixture-vulnerable', title: advisory.title, severity: 'low',
                    vulnerable_versions: '<2.0.0', patched_versions: '>=2.0.0', url: advisory.url,
                    findings: [{ version: '1.0.0', paths: ['fixture-vulnerable'] }], cwe: [],
                  },
                },
                muted: [],
                metadata: { vulnerabilities: { info: 0, low: 1, moderate: 0, high: 0, critical: 0 } },
              }
            : { actions: [], advisories: {}, muted: [], metadata: { vulnerabilities: { info: 0, low: 0, moderate: 0, high: 0, critical: 0 } } },
        );
      }
      res.writeHead(404, { 'content-type': 'application/json' });
      res.end('{"error":"not found"}');
    });
  })
  .listen(port, '127.0.0.1');
