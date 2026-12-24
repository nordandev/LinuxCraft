// Made by Nordan
use super::{Palette, STRONG, Screen, frame};
use crate::gui::local::Entry;
use iced::widget::{column, container, row, text};
use iced::{Center, Fill};

pub(super) fn steps<'a>(p: Palette, steps: impl IntoIterator<Item = &'a str>) -> Screen<'static> {
    let mut list = column![text("What to do").font(STRONG).size(14).color(p.ink)].spacing(12);
    for (index, step) in steps.into_iter().enumerate() {
        let number = container(
            text((index + 1).to_string())
                .font(STRONG)
                .size(12)
                .color(p.accent),
        )
        .center(26)
        .style(move |_| container::Style {
            background: Some(p.warm.into()),
            border: frame(p.edge, 13.),
            ..Default::default()
        });
        list = list.push(
            row![
                number,
                text(step.to_owned()).size(13).width(Fill).color(p.sub)
            ]
            .align_y(Center)
            .spacing(12),
        );
    }
    container(list).max_width(780).padding([12, 0]).into()
}

pub(super) fn input(p: Palette, entry: Entry) -> Screen<'static> {
    let review = "Select Review to see what LinuxCraft would change.";
    let confirm =
        "Check the proposed changes. Continue in the terminal only if they match what you want.";
    let instructions = match entry.id {
        "reinstall-native" => [
            "Check the detected package manager. Arch uses pacman. Debian and Ubuntu use apt.",
            "Select Review. LinuxCraft checks which installed versions are still available.",
            "Check the package list before continuing in the terminal. Use Back to cancel.",
        ],
        "save-profile" => [
            "Select the apps you want to include under Applications.",
            "Enter a new profile name. The profile also includes your current desktop switches.",
            "Select Save profile. You can find it under List setup profiles.",
        ],
        "load-profile" => [
            "Find the name under List setup profiles.",
            "Enter that name and select Review to compare it with this computer.",
            "Check the apps and settings that differ before you apply them.",
        ],
        "ping" | "lookup" | "traceroute" => [
            "Enter one hostname or IP address without a web address prefix or path.",
            "Select Review and check the destination.",
            "Select Run check to see the result here.",
        ],
        "broken-shortcut" | "snapshot-boot" | "wine-session" | "firefox-hardening" => [
            "Enter list and select Review to see the available entries.",
            "Go back, reopen this task and enter the target in the format shown in the field.",
            confirm,
        ],
        "io-change" => [
            "Find the disk and its available schedulers under Disk I/O schedulers.",
            "Enter the disk name and scheduler separated by a space. Select Review.",
            confirm,
        ],
        "custom-command" => [
            "Enter the full path to a program you trust, followed by its arguments.",
            "Select Review. Check the program path and every argument before continuing.",
            "Select Review in terminal to confirm or cancel the command.",
        ],
        "aur-build" => [
            "Enter the name of the helper you want to build, either yay or paru.",
            review,
            "Read the build files before you approve the build in the terminal.",
        ],
        "source-setup" => [
            "Enter one source from the field hint. For a PPA, use its owner and repository name.",
            review,
            confirm,
        ],
        "hypr-rule" => [
            "Enter a window or layer rule in the format shown above.",
            review,
            confirm,
        ],
        "hypr-preset" => [
            "Enter one preset name from the field hint, or enter undo to restore the previous configuration.",
            review,
            confirm,
        ],
        "ssh-setup" => [
            "Enter one action from the field hint. For a key transfer, include the account and host.",
            review,
            confirm,
        ],
        "mok-import" => [
            "Enter the full path to the certificate file. Verify its fingerprint with the issuer.",
            review,
            confirm,
        ],
        "tpm-boot" => [
            "Enter the volume name and LUKS UUID, separated by a space. Keep a working recovery passphrase.",
            review,
            confirm,
        ],
        "tpm-enroll" => [
            "Enter the UUID of the encrypted volume. Make sure a recovery passphrase still works.",
            review,
            confirm,
        ],
        "app-sandbox" => [
            "Enter the Flatpak app ID followed by the permission change shown in the field hint.",
            review,
            confirm,
        ],
        "firejail-profile" => [
            "Enter the executable name and the restriction you want, or use undo as shown above.",
            review,
            confirm,
        ],
        "service-create" => [
            "Enter the service scope, name and full program path in the format shown above.",
            review,
            confirm,
        ],
        "bootloader-repair" => [
            "Check the EFI partition first. Enter the boot loader, EFI mount point and partition identifier.",
            review,
            confirm,
        ],
        "input-policy" => [
            "Enter one setting and its new value using the options shown above.",
            review,
            confirm,
        ],
        _ => ["Enter a value in the format shown above.", review, confirm],
    };
    steps(p, instructions)
}
