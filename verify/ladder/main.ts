// tells whether a file is the program that runs, or one that another file imports
import { realpathSync } from "node:fs";
import { fileURLToPath } from "node:url";

/** `import.meta.main` says the same, but only since Node.js 24.2. Without it the older ones end in silence, as if all were right */
export const isMain = (url: string): boolean => process.argv[1] !== undefined && realpathSync(process.argv[1]) === fileURLToPath(url);
