import {createInterface} from 'node:readline';
import {setTimeout as sleep} from 'node:timers/promises';

// A cold local agent may take several seconds to start alongside other test workers.
export async function waitForCore(read,ready){
  const deadline=Date.now()+30000;
  do{
    const result=await read();
    if(ready(result))return result;
    await sleep(50);
  }while(Date.now()<deadline);
  throw Error(`Core did not reach expected state (${ready})`);
}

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
