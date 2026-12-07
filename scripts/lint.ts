// `bun run lint`: Prettier on src/, then every scripts/check-*.ts in name order.
import { readdirSync } from "node:fs";

const root = new URL("..", import.meta.url).pathname;
const checks = readdirSync(new URL(".", import.meta.url))
  .filter((name) => /^check-[\w-]+\.ts$/.test(name))
  .sort();
const steps = [
  [`${root}node_modules/.bin/prettier`, "--check", "src"],
  ...checks.map((name) => ["bun", `scripts/${name}`]),
];
for (const command of steps) {
  const { exitCode } = Bun.spawnSync(command, { cwd: root, stdio: ["inherit", "inherit", "inherit"] });
  if (exitCode !== 0) {
    console.error(`lint: ${command.join(" ")} failed`);
    process.exit(exitCode ?? 1);
  }
}
