import { useCallback, useRef, useState } from "react";
import type { SessionRecord } from "@floti/core";
import { bridgeFor } from "./bridge";
import { readable } from "./errors";

/** What a resume from History asks of the window. */
export interface ConversationResumeDeps {
  /** The grid the new session starts at. */
  grid: () => { cols: number; rows: number };
  /** Takes the session the host started on `host` and places it in a panel. */
  adopt: (host: string, record: SessionRecord) => void;
}

/** Where the resume of an ended session goes, in place of a panel of its own: what the window's `ConversationResumeDeps` are for the rest. */
export interface ResumePlace extends ConversationResumeDeps {
  /** The session it goes on from, which the host brings back as it was launched; absent where the host lists none. */
  ended?: number;
  /** Told what the session came back without, in sentences, when there is any. */
  warn: (warnings: readonly string[]) => void;
}

export interface ConversationResume {
  /** The key of the resume in flight (a session's id, or a group's), or null. */
  resuming: string | null;
  /**
   * Runs `task` as the one resume in flight, under `key`. Null, and `task` not
   * run, while another is in flight, so a second Enter or click sends nothing
   * while the first is on its way.
   */
  exclusive: <T>(key: string, task: () => Promise<T>) => Promise<T> | null;
  /**
   * Resumes a conversation on `host`, in the folder it ran in, as `agent`
   * when given, and places the session: the one it started, or the one the
   * host says already runs that conversation (`alreadyRunning`), which it
   * starts no second time. `place` says where, when not in a new panel.
   * Resolves to null when either is shown, else the
   * sentence it was refused with. It does not wait for one in flight;
   * `exclusive` does.
   */
  resumeOn: (
    host: string,
    sessionId: string,
    agent: string | undefined,
    place?: ResumePlace,
  ) => Promise<string | null>;
}

/**
 * History's resumes, from the palette, its Stopped group and a conversation
 * page: on the host the conversation is on, through that host's bridge, one
 * at a time.
 */
export function useConversationResume({ grid, adopt }: ConversationResumeDeps): ConversationResume {
  const [resuming, setResuming] = useState<string | null>(null);
  // Read synchronously, so two presses before a render still start one.
  const flight = useRef<string | null>(null);

  const exclusive = useCallback(<T,>(key: string, task: () => Promise<T>): Promise<T> | null => {
    if (flight.current !== null) return null;
    flight.current = key;
    setResuming(key);
    return task().finally(() => {
      flight.current = null;
      setResuming(null);
    });
  }, []);

  const resumeOn = useCallback(
    async (
      host: string,
      sessionId: string,
      agent: string | undefined,
      place?: ResumePlace,
    ): Promise<string | null> => {
      try {
        const to = place ?? { grid, adopt };
        const { cols, rows } = to.grid();
        const { session: record, warnings = [] } = await bridgeFor(host).invoke("history:resume", {
          sessionId,
          ...(agent === undefined || agent === "" ? {} : { agent }),
          ...(place?.ended === undefined ? {} : { session: place.ended }),
          cols,
          rows,
        });
        to.adopt(host, record);
        if (place !== undefined && warnings.length > 0) place.warn(warnings);
        return null;
      } catch (err: unknown) {
        return readable(err);
      }
    },
    [grid, adopt],
  );

  return { resuming, exclusive, resumeOn };
}
