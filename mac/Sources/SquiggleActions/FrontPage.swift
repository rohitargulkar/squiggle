import Foundation
import SquiggleCore

/// Asks a browser which page is showing. macOS checks with the user the first time, for each browser.
public enum FrontPage {
    /// nil when there is no page, the user said no, or the browser takes too long, as it does
    /// while macOS is still asking.
    @MainActor public static func address(in browser: Browser) async -> URL? {
        let output: String?? = await firstAnswer(within: 1.5) { answer in
            Task {
                let (status, output) = await CommandLineTool.run("/usr/bin/osascript", ["-e", script(for: browser)])
                answer(status == 0 ? output : nil)
            }
        }
        return (output ?? nil).flatMap(webAddress)
    }

    static func script(for browser: Browser) -> String {
        switch browser {
        case .chrome:
            // Private pages stay private.
            """
            tell application id "\(browser.rawValue)"
                if (count of windows) is 0 then return ""
                if mode of front window is "incognito" then return ""
                return URL of active tab of front window
            end tell
            """
        case .safari:
            """
            tell application id "\(browser.rawValue)"
                if (count of documents) is 0 then return ""
                return URL of front document
            end tell
            """
        }
    }

    /// Leaves out the browser's own pages, such as a new tab.
    static func webAddress(_ output: String) -> URL? {
        guard let url = URL(string: output.trimmingCharacters(in: .whitespacesAndNewlines)),
              ["http", "https"].contains(url.scheme?.lowercased()), url.host()?.isEmpty == false else { return nil }
        return url
    }
}
