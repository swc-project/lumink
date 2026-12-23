export const loadLocale = async (name) => {
  const url = new URL(`./${name}.json`, import.meta.url);
  try {
    const { default: messages } = await import(url, { with: { type: "json" } });
    return messages;
  } catch (error) {
    console.warn(error);
    return {};
  }
};
