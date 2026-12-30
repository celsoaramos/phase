import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { useGameDispatch } from "../../hooks/useGameDispatch.ts";
import { useGameStore } from "../../stores/gameStore.ts";
import type { WaitingFor } from "../../adapter/types.ts";
import { AmountInput, parseAmount } from "../mana/AmountInput.tsx";
import { ChoiceOverlay, ConfirmButton } from "./ChoiceOverlay.tsx";

type ShieldPreventionSplit = Extract<WaitingFor, { type: "ShieldPreventionSplit" }>;

/**
 * CR 615.7: the damaged player chooses how much of a limited shield goes to one
 * source's damage. The `[min, max]` window, the shield's text and its remaining
 * capacity are engine-provided; this modal only collects the number.
 */
export function ShieldPreventionSplitModal({ data }: { data: ShieldPreventionSplit["data"] }) {
  const { t } = useTranslation("game");
  const dispatch = useGameDispatch();
  const objects = useGameStore((s) => s.gameState?.objects);
  const [raw, setRaw] = useState(String(data.max));

  // A successor prompt (the next source) starts from its own window.
  useEffect(() => {
    setRaw(String(data.max));
  }, [data.damage_source, data.min, data.max, data.remaining]);

  const amount = parseAmount(raw, data.min, data.max);
  const sourceName = objects?.[data.damage_source]?.name ?? "";

  const handleCommit = useCallback(() => {
    if (amount === null) return;
    dispatch({ type: "SubmitPayAmount", data: { amount } });
  }, [dispatch, amount]);

  return (
    <ChoiceOverlay
      title={t("cardChoice.shieldSplit.title")}
      subtitle={t("cardChoice.shieldSplit.subtitle", {
        source: sourceName,
        shield: data.description,
        remaining: data.remaining,
      })}
      maxWidthClassName="max-w-md"
    >
      <div className="flex flex-col gap-3">
        <AmountInput
          raw={raw}
          onRawChange={setRaw}
          min={data.min}
          max={data.max}
          onSubmit={handleCommit}
          labels={{
            input: t("cardChoice.shieldSplit.inputAria"),
            decrease: t("mana.decreaseAmount"),
            increase: t("mana.increaseAmount"),
          }}
        />
        <ConfirmButton
          onClick={handleCommit}
          disabled={amount === null}
          label={
            amount === null
              ? t("cardChoice.shieldSplit.confirm")
              : t("cardChoice.shieldSplit.prevent", { value: amount, source: sourceName })
          }
        />
      </div>
    </ChoiceOverlay>
  );
}
