-- Each tool loan ends a week after checkout.
DEFINE TABLE borrows TYPE RELATION IN member OUT tool;
DEFINE FIELD due ON TABLE borrows TYPE datetime DEFAULT time::now() + 7d;

LET $borrower = member:17;
CREATE $borrower SET card = "M-017";
CREATE tool:["socket", 8] CONTENT {
    label: "Clé à douille",
    parts: ["handle", "8 mm socket"]
};
RELATE $borrower->borrows->tool:["socket", 8];

LET $cutoff = time::now() + 8d;
SELECT card, ->(borrows WHERE due < $cutoff)->tool.label AS reminders
FROM $borrower;
