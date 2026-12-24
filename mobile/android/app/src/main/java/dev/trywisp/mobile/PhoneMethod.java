package dev.trywisp.mobile;

import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;

/** A call the app may make by this method's name ({@link Phone}). */
@Retention(RetentionPolicy.RUNTIME)
@Target(ElementType.METHOD)
@interface PhoneMethod {
    /** It reads keys or the network: never on the thread that draws. */
    boolean slow() default false;
}
