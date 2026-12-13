import { Form, Link } from '@inertiajs/react';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function Administration({
    journals,
    journal,
    isSuperAdmin,
}: {
    journals: Journal[];
    journal: Journal | null;
    isSuperAdmin: boolean;
}) {
    return (
        <JournalLayout journal={journal} title="Journal administration">
            <Link href="/dashboard" className="text-sm underline">
                Dashboard
            </Link>
            <div className="mb-8 mt-4 flex flex-wrap items-center justify-between gap-4">
                <h1 className="font-serif text-5xl">Journal administration</h1>
                <nav className="flex flex-wrap gap-4 text-sm">
                    {isSuperAdmin && (
                        <Link href="/admin/institutions" className="underline">
                            Institutions
                        </Link>
                    )}
                    {isSuperAdmin && (
                        <Link href="/admin/payments" className="underline">
                            Platform payments
                        </Link>
                    )}
                    <Link href="/admin/journals" className="underline">
                        Journals
                    </Link>
                </nav>
            </div>
            {!journals.length && <p className="text-muted-foreground">No journals are available to manage.</p>}
            <div className="grid gap-4 sm:grid-cols-2">
                {journals.map((item) => (
                    <Card key={item.id}>
                        <CardHeader>
                            <CardTitle>{item.name}</CardTitle>
                            <p className="text-sm text-muted-foreground">{item.institution}</p>
                        </CardHeader>
                        <CardContent className="flex flex-wrap items-center gap-3">
                            <Link
                                className={buttonVariants({ variant: 'outline' })}
                                href={`/admin/journals/${item.id}/cms/pages`}
                            >
                                CMS pages
                            </Link>
                            <Link
                                className={buttonVariants({ variant: 'outline' })}
                                href={`/admin/journals/${item.id}/cms/menus`}
                            >
                                Navigation menus
                            </Link>
                            <Link
                                className={buttonVariants({ variant: 'outline' })}
                                href={`/admin/journals/${item.id}/cms/theme`}
                            >
                                Theme
                            </Link>
                            <Link
                                className={buttonVariants({ variant: 'outline' })}
                                href={`/admin/journals/${item.id}/subscriptions`}
                            >
                                Subscriptions
                            </Link>
                            <Link
                                className={buttonVariants({ variant: 'outline' })}
                                href={`/admin/journals/${item.id}/payments`}
                            >
                                Payments
                            </Link>
                            {journal?.id === item.id ? (
                                <>
                                    <Link
                                        className={buttonVariants({ variant: 'outline' })}
                                        href="/admin/announcements"
                                    >
                                        Announcements
                                    </Link>
                                    <Link
                                        className={buttonVariants({ variant: 'outline' })}
                                        href="/admin/journal-users"
                                    >
                                        Journal members
                                    </Link>
                                </>
                            ) : (
                                <Form action={`/admin/journals/${item.id}/select`} method="post">
                                    {({ processing }) => (
                                        <Button type="submit" disabled={processing}>
                                            Select journal
                                        </Button>
                                    )}
                                </Form>
                            )}
                        </CardContent>
                    </Card>
                ))}
            </div>
        </JournalLayout>
    );
}
