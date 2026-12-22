import { signal, View } from "nsh";
import { Button, type ButtonSize, type ButtonVariant } from "./Button";
import type { IconName } from "./Icon";

export interface ConfirmButtonProps {
  /** Initial button label before confirmation is requested. */
  label: string;
  /** Label of the confirmation button (defaults to `Confirm`). */
  confirmLabel?: string;
  /** Label of the cancel button (defaults to `Cancel`). */
  cancelLabel?: string;
  /** Accessible label for the initial button when `label` is ambiguous. */
  accessibilityLabel?: string;
  /** Accessible label for the confirm button. */
  confirmAccessibilityLabel?: string;
  onConfirm: () => void;
  variant?: ButtonVariant;
  confirmVariant?: ButtonVariant;
  size?: ButtonSize;
  icon?: IconName;
  busy?: boolean;
  disabled?: boolean;
  class?: string;
}

/** A two-step inline confirmation button: first press asks, second press runs `onConfirm`. */
export function ConfirmButton(props: ConfirmButtonProps) {
  const armed = signal(false);
  return (
    <If
      when={armed()}
      else={
        <Button
          variant={props.variant ?? "ghost"}
          size={props.size}
          icon={props.icon}
          label={props.label}
          accessibilityLabel={props.accessibilityLabel}
          busy={props.busy}
          disabled={props.disabled}
          class={props.class}
          onPress={() => armed.set(true)}
        />
      }
    >
      <View class="flex-row items-center gap-2">
        <Button
          variant={props.confirmVariant ?? "secondary"}
          size={props.size}
          label={props.confirmLabel ?? "Confirm"}
          accessibilityLabel={props.confirmAccessibilityLabel}
          busy={props.busy}
          disabled={props.disabled}
          onPress={() => {
            armed.set(false);
            props.onConfirm();
          }}
        />
        <Button
          variant="ghost"
          size={props.size}
          label={props.cancelLabel ?? "Cancel"}
          disabled={props.busy}
          onPress={() => armed.set(false)}
        />
      </View>
    </If>
  );
}
