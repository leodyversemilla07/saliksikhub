import { Form } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import JournalLayout from '@/layouts/JournalLayout';

export default function VerifyEmail({ email, status }: { email: string; status?: string }) {
    return (
        <JournalLayout journal={null} title="Verify your email">
            <h1 className="font-serif text-5xl">Verify your email</h1>
            <p className="mt-5 text-muted-foreground">Open the verification link sent to {email}.</p>
            {status && (
                <p role="status" className="mt-5">
                    {status}
                </p>
            )}
            <div className="mt-8 flex flex-wrap items-center gap-4">
                <Form action="/verify-email" method="post">
                    {({ processing }) => (
                        <Button type="submit" disabled={processing}>
                            Resend link
                        </Button>
                    )}
                </Form>
                <Form action="/logout" method="post">
                    <Button type="submit" variant="outline">
                        Sign out
                    </Button>
                </Form>
            </div>
        </JournalLayout>
    );
}
