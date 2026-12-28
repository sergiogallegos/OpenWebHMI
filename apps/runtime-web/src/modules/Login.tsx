import type { SessionIdentity } from "@openwebhmi/component-library";
import { useState } from "react";
import type { FormEvent } from "react";
import type { GatewayClient } from "../gatewayClient";

export const draftOnlyMessage = "DraftAuthor can pull and stage screen revisions only. Sign in with a Runtime account.";

type LoginProps = {
  client: GatewayClient;
  initialUser?: string;
  sessionError?: string;
  portable?: boolean;
  onAuthenticated(token: string, identity: SessionIdentity): void;
};

export function Login({ client, onAuthenticated, initialUser = "admin", portable, sessionError }: LoginProps) {
  const [username, setUsername] = useState(initialUser);
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(
    sessionError === undefined ? null : `Session ended. Sign in again. ${sessionError}`.trim(),
  );
  const [busy, setBusy] = useState(false);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const result = await client.login(username, password);
      if (!result.session_token) {
        setError(result.error ?? "Login failed");
        return;
      }
      if (result.roles.includes("DraftAuthor")) {
        setError(draftOnlyMessage);
        return;
      }
      onAuthenticated(result.session_token, { name: username, roles: result.roles });
    } catch (error) {
      setError(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <main style={{ ...styles.page, minHeight: portable ? "76vh" : styles.page.minHeight }}>
      <form onSubmit={submit} style={{ ...styles.form, boxSizing: portable ? "border-box" : undefined }}>
        <h1 style={styles.title}>OpenWebHMI</h1>
        {portable && (
          <p style={{ margin: 0, color: "#405466", fontSize: 14, lineHeight: 1.55 }}>
            Follow <strong>START-HERE.txt</strong> to launch the gateway with your audit key.
            Keep the gateway window open.
            On first use, save the admin password shown there.
            Sign in to view the simulated signals.
          </p>
        )}
        <label style={styles.label}>
          Username
          <input
            value={username}
            onChange={(event) => setUsername(event.target.value)}
            autoComplete="username"
            style={styles.input}
          />
        </label>
        <label style={styles.label}>
          Password
          <input
            type="password"
            value={password}
            onChange={(event) => setPassword(event.target.value)}
            autoComplete="current-password"
            style={styles.input}
          />
        </label>
        {error ? <div role="alert" style={styles.error}>{error}</div> : null}
        <button type="submit" disabled={busy} style={styles.button}>
          {busy ? "Signing in..." : "Sign in"}
        </button>
      </form>
    </main>
  );
}

const styles = {
  page: {
    minHeight: "100vh",
    display: "grid",
    placeItems: "center",
    background: "#f4f6f8",
    color: "#1f2933",
    fontFamily:
      'Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif',
  },
  form: {
    width: "min(360px, calc(100vw - 32px))",
    display: "grid",
    gap: 14,
    padding: 24,
    border: "1px solid #d9e2ec",
    borderRadius: 8,
    background: "#ffffff",
  },
  title: {
    margin: 0,
    fontSize: 24,
  },
  label: {
    display: "grid",
    gap: 6,
    fontSize: 13,
    fontWeight: 600,
  },
  input: {
    boxSizing: "border-box" as const,
    width: "100%",
    border: "1px solid #bcccdc",
    borderRadius: 6,
    padding: "9px 10px",
    font: "inherit",
  },
  button: {
    border: 0,
    borderRadius: 6,
    padding: "10px 12px",
    background: "#0079a9",
    color: "#ffffff",
    font: "inherit",
    fontWeight: 700,
  },
  error: {
    border: "1px solid #fca5a5",
    borderRadius: 6,
    padding: "8px 10px",
    background: "#fef2f2",
    color: "#991b1b",
    fontSize: 13,
  },
};
