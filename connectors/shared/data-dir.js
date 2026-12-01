import {homedir} from 'node:os';
import {join,resolve} from 'node:path';

export const dataDir = resolve(process.env.CALA_DATA_DIR || join(homedir(), '.cala'));
