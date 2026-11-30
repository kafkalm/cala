import {createInterface} from 'node:readline';

// stderr chunks can split the startup message, including in the middle of the port.
export async function coreAddress(child) {
  const lines = createInterface({input: child.stderr});
  try {
    for await (const line of lines) {
      const match = /^Cala host listening on (127\.0\.0\.1:\d+) /.exec(line);
      if (match) return 'http://' + match[1];
    }
    throw new Error('Core exited before announcing its listening address');
  } finally {
    lines.close();
  }
}
