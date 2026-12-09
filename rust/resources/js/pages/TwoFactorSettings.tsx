import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout from '@/layouts/JournalLayout';

const settings = '/user/two-factor-authentication';

export default function TwoFactorSettings({
    enabled,
    secret,
    recoveryCodes,
    status,
}: {
    enabled: boolean;
    secret: string | null;
    recoveryCodes: string[] | null;
    status?: string;
}) {
    return (
        <JournalLayout journal={null} title="Two-factor authentication">
            <div className="mx-auto grid max-w-xl gap-6">
                <Link href="/profile" className="w-fit text-sm underline">
                    Profile
                </Link>
                <h1 className="font-serif text-4xl">Two-factor authentication</h1>
                {status && (
                    <p className="text-sm" role="status">
                        {status}
                    </p>
                )}
                {recoveryCodes && (
                    <Card>
                        <CardHeader>
                            <CardTitle>Save your recovery codes</CardTitle>
                        </CardHeader>
                        <CardContent className="grid gap-4">
                            <p className="text-sm text-muted-foreground">
                                Store these codes somewhere safe. Each code can be used once if you lose access to your
                                authenticator.
                            </p>
                            <ul className="grid gap-2 rounded-md bg-muted p-4 font-mono text-sm sm:grid-cols-2">
                                {recoveryCodes.map((code) => (
                                    <li key={code}>{code}</li>
                                ))}
                            </ul>
                        </CardContent>
                    </Card>
                )}
                {enabled ? (
                    <>
                        <p className="text-sm">Two-factor authentication is enabled.</p>
                        <SettingsForm
                            action="/user/two-factor-recovery-codes"
                            label="Generate new recovery codes"
                            code="Authenticator or recovery code"
                        />
                        <SettingsForm
                            action={settings}
                            method="delete"
                            label="Disable two-factor authentication"
                            code="Authenticator or recovery code"
                        />
                    </>
                ) : secret ? (
                    <>
                        <div className="grid gap-2 text-sm">
                            <p>Enter this setup key in your authenticator app as a time-based account.</p>
                            <code className="break-all rounded-md bg-muted p-4">{secret}</code>
                        </div>
                        <SettingsForm
                            action="/user/confirmed-two-factor-authentication"
                            label="Enable two-factor authentication"
                            code="Six-digit authenticator code"
                            numeric
                        />
                    </>
                ) : (
                    <SettingsForm action={settings} label="Set up two-factor authentication" />
                )}
            </div>
        </JournalLayout>
    );
}

function SettingsForm({
    action,
    method = 'post',
    label,
    code,
    numeric = false,
}: {
    action: string;
    method?: 'post' | 'delete';
    label: string;
    code?: string;
    numeric?: boolean;
}) {
    return (
        <Form action={action} method={method} resetOnError resetOnSuccess className="grid gap-4 rounded-lg border p-4">
            {({ errors, processing }) => (
                <>
                    <AccountField
                        label="Current password"
                        name="current_password"
                        type="password"
                        autoComplete="current-password"
                        required
                        error={errors.current_password}
                    />
                    {code && (
                        <AccountField
                            label={code}
                            name="code"
                            inputMode={numeric ? 'numeric' : 'text'}
                            autoComplete="one-time-code"
                            autoCapitalize="none"
                            spellCheck={false}
                            maxLength={numeric ? 6 : 64}
                            required
                            error={errors.code}
                        />
                    )}
                    <Button
                        type="submit"
                        variant={method === 'delete' ? 'destructive' : 'default'}
                        className="w-fit"
                        disabled={processing}
                    >
                        {label}
                    </Button>
                </>
            )}
        </Form>
    );
}
