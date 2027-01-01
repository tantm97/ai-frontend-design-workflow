// Globals the Studio browser code sets or reads (type check only, tsconfig.json).
interface Window {
  /** The Studio state (core/studio/app/state.js), for debugging and the e2e test. */
  __dfwStudio: unknown;
  /** Set by overlay.js so a second copy in the same page does nothing. */
  __dfwOverlay: boolean;
  /** Set by quiet.js in a page with sound or film: what lets the presented page make a sound. */
  __dfwQuiet?: {
    acted(): void;
    /** Canvas only: hold the loops of the page (core/studio/quiet/hold.js). */
    hold?(on: boolean): void;
    own?: Pick<typeof globalThis, 'requestAnimationFrame' | 'cancelAnimationFrame' | 'setTimeout' | 'clearTimeout'>;
  };
  /** Canvas only: whether the page moves (core/studio/overlay/motion.js). */
  __dfwMotion?: { ask(on: boolean): void; asked(): boolean };
  /** Set by live.js so a second copy in the same page does nothing. */
  __dfwLive: boolean;
  /** Comment-target helper overlay.js shares with live.js in a running app. */
  __dfwTargetInfo: (el: Element) => Record<string, unknown>;
  /** e2e marker: set in a frame to tell a patched frame from a reloaded one. */
  __dfwKept: boolean;
}
