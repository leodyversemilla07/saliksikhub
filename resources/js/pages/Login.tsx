import { Form, Link } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import JournalLayout from '@/layouts/JournalLayout';

export default function Login({ status }: { status?: string }) {
    return (
        <JournalLayout journal={null} title="Sign in">
            <div className="mx-auto max-w-sm">
                <h1 className="mb-8 font-serif text-5xl">Sign in</h1>
                {status && (
                    <p className="mb-5 text-sm" role="status">
                        {status}
                    </p>
                )}
                <Form action="/login" method="post" resetOnError={['password']} className="grid gap-5">
                    {({ errors, processing }) => (
                        <>
                            <label className="grid gap-2 text-sm">
                                Email
                                <Input
                                    required
                                    type="email"
                                    name="email"
                                    autoComplete="username"
                                    aria-invalid={!!errors.email}
                                />
                                {errors.email && (
                                    <span className="text-destructive" role="alert">
                                        {errors.email}
                                    </span>
                                )}
                            </label>
                            <label className="grid gap-2 text-sm">
                                Password
                                <Input
                                    required
                                    type="password"
                                    name="password"
                                    autoComplete="current-password"
                                    aria-invalid={!!errors.password}
                                />
                                {errors.password && (
                                    <span className="text-destructive" role="alert">
                                        {errors.password}
                                    </span>
                                )}
                            </label>
                            <label className="flex items-center gap-2 text-sm">
                                <input type="checkbox" name="remember" value="1" /> Remember me
                            </label>
                            <Button type="submit" disabled={processing}>
                                Sign in
                            </Button>
                        </>
                    )}
                </Form>
                <div className="mt-5 flex justify-between gap-4 text-sm">
                    <Link href="/forgot-password" className="underline">
                        Forgot password?
                    </Link>
                    <Link href="/register" className="underline">
                        Create account
                    </Link>
                </div>
            </div>
        </JournalLayout>
    );
}
