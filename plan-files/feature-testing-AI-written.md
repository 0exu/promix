# Promix Feature Testing Checklist

## 1. Introduction

This document provides a manual testing checklist for the newly introduced features of the Promix Text Editor.

The purpose is to verify the functionality of new features, identify possible issues, and maintain a record of testing results.

## 2. Features to Test

### A. File Operations

| Test ID | Feature | Test Procedure | Expected Result | Status |
|---|---|---|---|---|
### Test Evidence

#### TC-01: Open File (Ctrl + O)
File selection dialog appeared successfully.<img width="1908" height="796" alt="Screenshot 2026-12-09 112338" src="https://github.com/user-attachments/assets/86e929c5-82d0-43df-bd73-dfd4d5fad592" />

#### TC-02: New File (Ctrl + N)
A new file was created and opened successfully.
<img width="773" height="962" alt="Screenshot 2026-12-09 112227" src="https://github.com/user-attachments/assets/b8024108-b3d9-4d2f-be19-782f2e7612ca" />

### B. Search and Replace

| Test ID | Feature | Test Procedure | Expected Result | Status |
|---|---|---|---|---|
| TC-03 | Find | Press Ctrl + F and enter a word | Matching text should be located | Not Run |
| TC-04 | Global Search | Activate the global search feature | Search should work across files | Not Run |
| TC-05 | Regex Search | Enter a valid regular expression | Matching patterns should be identified | Not Run |
| TC-06 | Exact Match | Toggle exact-match mode using Ctrl + E | Search should respect exact matching | Not Run |
| TC-07 | Find Next | Press Enter during search | Next matching result should be selected | Not Run |
| TC-08 | Replace | Use the replace operation and its Tab shortcut | Selected matching text should be replaced | Not Run |

### C. Binary Library Testing

| Test ID | Feature | Test Procedure | Expected Result | Status |
|---|---|---|---|---|
| TC-09 | Binary File Handling | Open a supported binary file | Application should handle the file safely | Not Run |
| TC-10 | Binary File Accuracy | Test different supported binary files | Results should be consistent and accurate | Not Run |

**Note:** Run `git pull` before starting Binary Library testing to ensure that the latest project version is being tested.

## 3. Known Issues

An indentation-related bug has been reported in the project updates.

This issue should be monitored during testing, particularly when inserting new lines or working with indentation.

## 4. Testing Status

The following statuses are used to track testing progress:

- Not Run: Testing has not started.
- Pass: The feature works as expected.
- Fail: Unexpected behaviour has been observed.

All test cases are currently marked as Not Run because testing results have not yet been verified.

## 5. Bug Reporting Guidelines

If any unexpected behaviour is found, record the following information:

1. Test ID
2. Feature name
3. Steps to reproduce the issue
4. Expected result
5. Actual result
6. Screenshot or error message, if available

## 6. Conclusion

This testing checklist provides a structured approach to manually evaluating the newly introduced Promix features.

It will help maintain testing consistency, identify potential bugs, and improve the overall reliability of the application.

**Project:** Promix Text Editor

**Document Type:** Manual Feature Testing Checklist

**Testing Status:** Pending
