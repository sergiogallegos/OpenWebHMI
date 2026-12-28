import { useEffect, useMemo, useState } from "react";
import type { BoundValue } from "@openwebhmi/component-library";
import type { TagValue } from "@openwebhmi/protocol";
import type { GatewayClient } from "./gatewayClient";

export function useTagBindings(client: GatewayClient, paths: string[]) {
  const stableKey = useMemo(() => pathsKey(paths), [paths]);
  const stablePaths = useMemo(
    () => (stableKey.length === 0 ? [] : stableKey.split("\n")),
    [stableKey],
  );
  const [snapshot, setSnapshot] = useState<{
    client: GatewayClient;
    paths: string[];
    values: Record<string, BoundValue | undefined>;
  }>();

  useEffect(() => {
    let active = true;
    setSnapshot({ client, paths: stablePaths, values: {} });

    const unsubscribers = stablePaths.map((path) =>
      client.subscribe(path, (update) => {
        if (!active) return;
        setSnapshot((current) => ({
          client,
          paths: stablePaths,
          values: { ...current?.values, [path]: update },
        }));
      }),
    );

    return () => {
      active = false;
      for (const unsubscribe of unsubscribers) {
        unsubscribe();
      }
    };
  }, [client, stablePaths]);

  const boundValues =
    snapshot?.client === client && snapshot.paths === stablePaths ? snapshot.values : {};

  const writeTag = (path: string, value: TagValue) => {
    client.writeTag(path, value);
  };

  return { boundValues, writeTag };
}

function pathsKey(paths: string[]): string {
  return [...new Set(paths)].sort().join("\n");
}
