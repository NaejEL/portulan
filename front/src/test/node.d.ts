// The component tests read repository files (schema, API document, mock sources). Only the few Node
// functions they use are declared, so that no extra package is needed for the types.
declare module 'node:fs' {
  export function readFileSync(path: string, encoding: 'utf8'): string;
  export function readdirSync(path: string): string[];
  export function statSync(path: string): { isDirectory(): boolean };
  export function existsSync(path: string): boolean;
}
declare module 'node:path' {
  export function join(...parts: string[]): string;
  export function resolve(...parts: string[]): string;
}
declare const process: { cwd(): string; env: Record<string, string | undefined> };
