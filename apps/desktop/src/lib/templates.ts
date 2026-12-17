import { api } from "./api";

export type Starter = {
  id: string;
  name: string;
  pages: number;
  outline: {
    sections: { title: string; hidden: boolean }[];
    style: { name: string; color: string; centered: boolean; serif: boolean; rule: boolean; uppercase: boolean };
  };
};

export async function loadTemplates() {
  const { starters, saved } = await api<{ starters: Starter[]; saved: (Starter & {kind: string})[] }>("preset.list");
  return [...starters, ...saved.filter(item => item.kind === "starter")];
}
