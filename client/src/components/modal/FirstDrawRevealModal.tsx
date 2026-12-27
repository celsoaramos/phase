import { useTranslation } from "react-i18next";

import { useCanActForWaitingState } from "../../hooks/usePlayerId.ts";
import { useGameStore } from "../../stores/gameStore.ts";
import { DialogShell } from "./DialogShell.tsx";

/**
 * CR 701.20a + CR 121.1: "You may reveal the first card you draw each turn as
 * you draw it" — one offer per source. Revealing publishes the drawn card and
 * lets that source's "Whenever you reveal … this way" abilities trigger.
 */
export function FirstDrawRevealModal() {
  const canActForWaitingState = useCanActForWaitingState();
  const waitingFor = useGameStore((s) => s.waitingFor);
  const dispatch = useGameStore((s) => s.dispatch);
  const { t } = useTranslation("game");

  if (waitingFor?.type !== "FirstDrawRevealChoice") return null;
  if (!canActForWaitingState) return null;

  return (
    <DialogShell
      eyebrow={t("firstDrawReveal.eyebrow")}
      title={t("firstDrawReveal.title")}
      subtitle={t("firstDrawReveal.subtitle")}
      previewObjectId={waitingFor.data.object_id}
    >
      <div className="flex flex-col gap-2 px-3 py-3 lg:px-5 lg:py-5">
        <button
          onClick={() =>
            dispatch({ type: "DecideOptionalEffect", data: { accept: true } })
          }
          className="rounded-[16px] border border-white/8 bg-white/5 px-4 py-3 text-left transition hover:bg-white/8 hover:ring-1 hover:ring-cyan-400/30"
        >
          <span className="font-semibold text-white">
            {t("firstDrawReveal.reveal")}
          </span>
        </button>
        <button
          onClick={() =>
            dispatch({ type: "DecideOptionalEffect", data: { accept: false } })
          }
          className="rounded-[16px] border border-white/8 bg-white/5 px-4 py-3 text-left transition hover:bg-white/8 hover:ring-1 hover:ring-amber-400/30"
        >
          <span className="font-semibold text-white">
            {t("firstDrawReveal.decline")}
          </span>
        </button>
      </div>
    </DialogShell>
  );
}
