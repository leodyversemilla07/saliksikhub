import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import JournalLayout from '@/layouts/JournalLayout';

export default function TwoFactorChallenge() {
    return (
        <JournalLayout journal={null} title="Two-factor sign-in">
            <div className="mx-auto grid max-w-sm gap-6">
                <h1 className="font-serif text-4xl">Two-factor sign-in</h1>
                <Form action="/two-factor-challenge" method="post" resetOnError={['code']} className="grid gap-4">
                    {({ errors, processing }) => (
                        <>
                            <AccountField
                                label="Authenticator or recovery code"
                                name="code"
                                autoComplete="one-time-code"
                                autoCapitalize="none"
                                spellCheck={false}
                                maxLength={64}
                                required
                                error={errors.code}
                            />
                            <Button type="submit" disabled={processing}>
                                Verify and sign in
                            </Button>
                        </>
                    )}
                </Form>
                <Link href="/login" className="text-sm underline">
                    Back to sign in
                </Link>
            </div>
        </JournalLayout>
    );
}
