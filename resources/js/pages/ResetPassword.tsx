import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import JournalLayout from '@/layouts/JournalLayout';

export default function ResetPassword({
    email,
    token,
    status,
}: {
    email: string;
    token: string | null;
    status?: string;
}) {
    const title = token ? 'Choose a new password' : 'Reset your password';
    return (
        <JournalLayout journal={null} title={title}>
            <div className="mx-auto max-w-sm">
                <h1 className="mb-8 font-serif text-5xl">{title}</h1>
                {status && (
                    <p className="mb-5 text-sm" role="status">
                        {status}
                    </p>
                )}
                <Form
                    action={token ? '/reset-password' : '/forgot-password'}
                    method="post"
                    resetOnError={['password', 'password_confirmation']}
                    className="grid gap-5"
                >
                    {({ errors, processing }) => (
                        <>
                            <AccountField
                                name="email"
                                label="Email"
                                type="email"
                                autoComplete="username"
                                defaultValue={email}
                                readOnly={!!token && !!email}
                                required
                                error={errors.email}
                            />
                            {token && (
                                <>
                                    <input type="hidden" name="token" value={token} />
                                    <AccountField
                                        name="password"
                                        label="New password"
                                        type="password"
                                        autoComplete="new-password"
                                        minLength={8}
                                        required
                                        error={errors.password}
                                    />
                                    <AccountField
                                        name="password_confirmation"
                                        label="Confirm password"
                                        type="password"
                                        autoComplete="new-password"
                                        minLength={8}
                                        required
                                        error={errors.password_confirmation}
                                    />
                                </>
                            )}
                            <Button type="submit" disabled={processing}>
                                {token ? 'Save new password' : 'Email me a reset link'}
                            </Button>
                        </>
                    )}
                </Form>
                <Link href="/login" className="mt-5 inline-block text-sm underline">
                    Back to sign in
                </Link>
            </div>
        </JournalLayout>
    );
}
