import { createContext } from "react";
import type { ConsoleTarget } from "./Console";
/** Memory-only address handoff; SSH trust and key use remain in Console. */
export const DirectSshContext = createContext<((target: ConsoleTarget) => void) | null>(null);
