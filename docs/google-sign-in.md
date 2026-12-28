# The Google client for calendars

“Sign in with Google” in Dockyard Center appears only when Dockyard has an OAuth client: an id and a secret with which it introduces itself to Google. A maintainer makes one in Google Cloud, once. It is free of charge.
This page says how, and what has to be done before everybody can use it. How the program uses the client is in [architecture.md](architecture.md), under “Signing in with Google”.

Written on 28 December 2026 from Google's documentation. Nobody has gone through these steps for Dockyard yet, and the names of buttons in Google Cloud change often. What could not be confirmed is marked with **(not confirmed)**.

## Making the client

1. Open the [Google Cloud console](https://console.cloud.google.com/) and make a new project, for example `dockyard`. Use one that is only for this.
2. In **APIs & Services > Library** find **Google Calendar API** and click **Enable**. Without it Dockyard says that the API has to be turned on.
3. Open **Google Auth platform > Branding** and click **Get started**. Give the name of the program and an e-mail address for support. People see both on Google's page, so do not use a private address for a public client.
4. **Audience**, asked in the same place, says who may sign in:
   - **Internal**: only people from your Google Workspace organization. No verification, no warning and no limit of days. The project has to belong to that organization.
   - **External**: everybody with a Google account, with the limits described below.
   - Google also describes a **Personal** type, only for the account that made the project. It cannot be changed later, so do not choose it for a client meant for others.
5. In **Data Access > Add or remove scopes** add exactly these two, and no others:
   - `https://www.googleapis.com/auth/calendar.calendarlist.readonly`
   - `https://www.googleapis.com/auth/calendar.events.readonly`
6. With **External**, in **Audience > Test users** add the accounts that will try it. Others are refused as long as the project is in testing.
7. In **Clients > Create client** choose **Desktop app** as the type and any name. Leave the option about AI agents off. No return address has to be given: for this type Google accepts `http://127.0.0.1` with any port.
8. Download the JSON file right away. The whole secret can be seen and downloaded only when the client is made.

## Giving it to Dockyard

**On one computer:** name the file `google-client.json` and put it in the settings folder, `%APPDATA%\app.polka.launcher`. Go to another section of Dockyard Center and back to Connections. The button is there, without a restart.

**In a build for others:** set the variable for the time of the build. The file in the settings folder comes first when there are both.

```powershell
$env:DOCKYARD_GOOGLE_CLIENT = 'the-id|the-secret'
cargo build --release
```

`tools\release.ps1` was not changed for this and was not tried with it.

Never put the file or the values in the repository, an issue or a log. In a program that people download, the secret can be read out by anyone, and Google says it is not treated as a secret for this type of client. What protects a sign-in is that the answer comes back only to this computer and is useless without a value that Dockyard keeps to itself (PKCE). Somebody who takes the client out can still pretend to be Dockyard on Google's page and use up its limits.

## Testing and production

| State of an External project | Who can sign in | What they notice |
|---|---|---|
| Testing | up to 100 people from the list of test users | Google ends every sign-in after 7 days, and Dockyard asks to sign in again |
| In production, not verified | everybody, but only 100 new people over the whole life of the project | a warning that Google has not verified the program, which has to be passed by hand |
| In production, verified | everybody | nothing |

- **Audience > Publish app** moves the project from testing to production. The hundred people of an unverified one cannot be counted from zero again.
- A sign-in also ends when nobody uses it for 6 months, when the person takes the consent back, and when the same account signs in with the same client more than 100 times: then the oldest ones stop working.
- Google deletes a client that nobody has used for 6 months. It writes about it 30 days before, and the client can be brought back for 30 days after.
- Administrators of work and school accounts may block programs they do not know. Google then says so on its own page.

## Before giving it to everybody

Verification is needed for rights that Google calls sensitive. Whether these two are is shown next to them in **Data Access** **(not confirmed)**; expect that they are, because they show private data. Google then wants:

- a public page of the program and a privacy policy in the same domain, which has to be confirmed in Search Console,
- a reason for each of the two rights,
- a film that shows the sign-in and what the program does with the data. An unlisted one on YouTube is enough,
- up to 10 days for an answer, according to Google.

The privacy policy has to say what is true of Dockyard: the calendars are read straight from Google to the person's computer, the events are only in memory, the pass is in Windows Credential Manager, and nothing goes to the makers of Dockyard or to anyone else.

## When something is wrong

| What Dockyard says | What to check |
|---|---|
| a valid `google-client.json` is missing | the name of the file, that its type is Desktop app, and that the client was not deleted. Google refused it, or the file cannot be read |
| Google Calendar API has to be turned on | step 2. It can take a few minutes. Dockyard knows it by the reason `accessNotConfigured` or `SERVICE_DISABLED` **(not confirmed)** |
| Google signed Dockyard out | in testing it comes every 7 days. Otherwise the consent was taken back, or the password was changed |
| one consent is missing | the person left one of the two boxes empty on Google's page |

Signing out in Dockyard asks Google to take the consent back. Google describes it as the consent of the person for the program, so Dockyard on another computer with the same account and client is most likely signed out as well **(not confirmed)**. For the same reason Dockyard does not do it after a sign-in that was cancelled or failed: the pass is forgotten, and the consent stays on the person's Google account page until they take it back or sign in and out.
